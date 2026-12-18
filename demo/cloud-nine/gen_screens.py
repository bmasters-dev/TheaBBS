#!/usr/bin/env python3
"""Cloud Nine BBS demo: write the board's screens (demo/cloud-nine/screens/).

    python3 -I demo/cloud-nine/gen_screens.py

The screens are written from the helpers here so the look stays the same everywhere: the
glass bar with the logo along the top, the glass footer, paper panels, glass buttons and the
icon tiles. The .ron files it writes are what the build copies into the board; edit this
script and run it again rather than the files (or edit the files and stop using this).

Every picture is named "shared:img/<name>": the board's screens/shared/img/, filled by
prepare_art.py (build/art). The paper, glass and bubble pieces are named by their size
(paper-1400-840.png), and prepare_art.py makes each size a screen names. The sizes of the
lettering and the mascot are read from build/art, so run prepare_art.py once first.

The menus and timers of each screen come from the starter screen of the same name, so
nothing the starter can reach is lost.
"""

import os
import re
import sys

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
STARTER = os.path.join(REPO, "starter", "screens")
OUT = os.path.join(HERE, "screens")
ART = os.path.join(HERE, "build", "art")

# Colors
INK = "#0f3460"          # body text on paper
HEAD = "#0b63b8"         # headings on paper
SOFT = "#3d6f98"         # quieter text on paper
NOTE_INK = "#4a3c08"     # text on the yellow sticky note
ERR = "#b3261e"          # form errors
OK = "#1e7d22"           # "on"
OFF = "#9a3412"          # "off"
CAP_SHADOW = "#00306a"   # under white captions on glass


def q(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


def img_size(name):
    with Image.open(os.path.join(ART, name)) as im:
        return im.size


def font(size, *style, face="sans"):
    st = ", ".join(style)
    return f"Font(face: {q(face)}, size: (0, {size}), style: [{st}])"


def text(rect, s, size=26, color=INK, style=(), align="Left", wrap=False, shadow=None, face="sans"):
    parts = [f"rect: {tuple(rect)}", f"text: {q(s)}", f"font: {font(size, *style, face=face)}",
             f"color: {q(color)}"]
    if align != "Left":
        parts.append(f"align: {align}")
    if wrap:
        parts.append("wrap: true")
    if shadow:
        parts.append(f"shadow: Some(Shadow(depth: {shadow[0]}, color: {q(shadow[1])}))")
    return f"Text({', '.join(parts)})"


def image(rect, name, fit=None, alt="", opacity=None):
    parts = [f"rect: {tuple(rect)}", f"src: {q('shared:img/' + name)}"]
    if fit:
        parts.append(f"fit: {fit}")
    if opacity is not None:
        parts.append(f"opacity: Some({opacity})")
    parts.append(f"alt: {q(alt)}")
    return f"Image({', '.join(parts)})"


def paper(x, y, w, h):
    return image((x, y, w, h), f"paper-{w}-{h}.png")


def note(x, y, w, h):
    return image((x, y, w, h), f"note-{w}-{h}.png")


def strip(x, y, w, h):
    return image((x, y, w, h), f"strip-{w}-{h}.png")


def darkglass(x, y, w, h):
    return image((x, y, w, h), f"darkglass-{w}-{h}.png")


def bubble(x, y, w, h):
    return image((x, y, w, h), f"bubble-{w}-{h}.png")


def opt_key(key):
    return f", key: Some(Key({q(key)}))" if key else ""


def actions(acts):
    return "[" + ", ".join(acts) + "]"


def glass(x, y, w, h, caption, acts, color="blue", key=None, tip="", label="", size=None):
    """A glossy glass button: the plate is an ImageButton (normal, hover, pressed) and the
    caption a Text drawn over it. label is what a screen reader says (the caption if not
    given)."""
    size = size or (26 if h >= 64 else 23)
    base = f"shared:img/glass-{color}-{w}-{h}"
    btn = (f"Button(rect: {(x, y, w, h)}, style: ImageButton(normal: {q(base + '-n.png')}, "
           f"hover: Some({q(base + '-h.png')}), pressed: Some({q(base + '-p.png')}))"
           f"{opt_key(key)}, tip: {q(tip)}, label: {q(label or caption)}, actions: {actions(acts)})")
    ty = y + round((h - size * 1.2) / 2) - 1
    cap = text((x + 6, ty, w - 12, round(size * 1.3)), caption, size, "white", ("Bold",), "Center",
               shadow=(1, CAP_SHADOW))
    return [btn, cap]


def glass_off(x, y, w, h, caption, size=None):
    """A glass button that can't be pressed (gray), with its caption."""
    size = size or (26 if h >= 64 else 23)
    ty = y + round((h - size * 1.2) / 2) - 1
    return [image((x, y, w, h), f"glass-gray-{w}-{h}-n.png"),
            text((x + 6, ty, w - 12, round(size * 1.3)), caption, size, "#6b7785", (), "Center")]


TILE_W, TILE_H = 240, 290
TILE_K = [1.0]   # the scale tiles are drawn at; section() sets it for its tiles


def tile(x, y, icon, label, acts, key=None, tip="", sub=None, sub_color=SOFT, speak=None, badge=None,
         label_color=INK, k=None):
    """An icon tile: the icon as an ImageButton that lights up on a glass bubble, its label and
    an optional line under it. badge: (condition, text) for a small red "3 new" pill. k scales
    the whole tile."""
    k = k or TILE_K[0]
    b = f"shared:img/tile-{icon}"
    W, H = round(TILE_W * k), round(TILE_H * k)
    out = [f"Button(rect: {(x, y, W, H)}, style: ImageButton(normal: {q(b + '-n.png')}, "
           f"hover: Some({q(b + '-h.png')}), pressed: Some({q(b + '-p.png')})){opt_key(key)}, "
           f"tip: {q(tip)}, label: {q(speak or label)}, actions: {actions(acts)})"]
    out.append(text((x - 40, y + round(194 * k), W + 80, round(40 * k)), label, round(29 * k), label_color, ("Bold",),
                    "Center"))
    if sub:
        out.append(text((x - 30, y + round(236 * k), W + 60, round(56 * k)), sub, round(21 * k), sub_color,
                        ("Italic",), "Center", wrap=True))
    if badge:
        cond, s = badge
        out.append(f"If(when: {q(cond)}, then: [ {image((x + 150, y + 2, 110, 48), 'badge.png')}, "
                   f"{text((x + 154, y + 12, 102, 28), s, 21, 'white', ('Bold',), 'Center', shadow=(1, '#7a1500'))} ])")
    return out


def tile_off(x, y, icon, label, why):
    """A tile that is closed for now: the icon grayed, with why."""
    return [image((x, y, TILE_W, TILE_H), f"tile-{icon}-off.png"),
            text((x - 40, y + 194, TILE_W + 80, 40), label, 29, "#7a8794", ("Bold",), "Center"),
            text((x - 30, y + 236, TILE_W + 60, 56), why, 21, "#7a8794", ("Italic",), "Center", wrap=True)]


def header(title_key, title_text):
    """The glass bar along the top: the mascot's head, the board's lettering, the screen's
    title lettering on the right and the date under it."""
    lw, lh = img_size("logo.png")
    k = 92 / lh
    lw2 = round(lw * k)
    tw, th = img_size(f"title-{title_key}.png")
    k2 = 76 / th
    tw2 = round(tw * k2)
    return [
        image((0, 0, 1920, 128), "headbar.png"),
        image((18, 10, 98, 98), "icon-cloud.png"),
        image((112, 12, lw2, 92), "logo.png", alt="Cloud Nine BBS"),
        image((1900 - tw2, 2, tw2, 76), f"title-{title_key}.png", alt=title_text),
        text((1000, 76, 890, 32), "{date.weekday} {date.today} · {time.now}", 23, SOFT, (), "Right"),
    ]


def menu_note(x, y, w, h, title, body, more=()):
    """The yellow sticky note with a heading and some words."""
    return [note(x, y, w, h),
            text((x + 44, y + 38, w - 100, 46), title, 34, "#7a4b00", ("Bold",)),
            text((x + 44, y + 92, w - 100, h - 150), body, 24, NOTE_INK, (), wrap=True), *more]


# ---------------------------------------------------------------- screen files

def starter_head(name):
    """The starter screen's own lines up to its items: title, transition, menus, timers."""
    with open(os.path.join(STARTER, f"{name}.screen", "screen.ron"), encoding="utf-8") as f:
        src = f.read()
    head = src[src.index("Screen("):src.index("    items: [")]
    return head


def write(name, comment, bg, items, include_footer=True, head=None):
    head = head if head is not None else starter_head(name)
    head = re.sub(r'    background: [^\n]*\n', f'    background: Image(src: "shared:img/{bg}", fit: Cover),\n',
                  head, count=1)
    head = re.sub(r'    margin: [^\n]*\n', "", head)
    lines = ["// " + l for l in comment.strip().split("\n")]
    body = []

    def add(x, depth=2):
        if isinstance(x, list):
            for i in x:
                add(i, depth)
        else:
            body.append("    " * depth + x + ",")
    add(items)
    if include_footer:
        body.append('        Include("parts/footer"),')
    ron = "\n".join(lines) + "\n" + head + "    items: [\n" + "\n".join(body) + "\n    ],\n)\n"
    d = os.path.join(OUT, f"{name}.screen")
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "screen.ron"), "w", encoding="utf-8") as f:
        f.write(ron)


def If(cond, then, otherwise=None):
    def flat(xs):
        out = []
        for x in xs:
            out.extend(flat(x) if isinstance(x, list) else [x])
        return out
    s = f"If(when: {q(cond)}, then: [ " + ", ".join(flat(then)) + " ]"
    if otherwise:
        s += ", else: [ " + ", ".join(flat(otherwise)) + " ]"
    return s + ")"


# The waving mascot with its sign: where the sign is, as parts of the picture.
SIGN = (0.275, 0.585, 0.50, 0.155)


def mascot_sign(x, y, w, words, size=40):
    mw, mh = img_size("mascot-wave.png")
    h = round(w * mh / mw)
    sx, sy = x + round(SIGN[0] * w), y + round(SIGN[1] * h)
    sw, sh = round(SIGN[2] * w), round(SIGN[3] * h)
    return [image((x, y, w, h), "mascot-wave.png", alt="The Cloud Nine mascot, a smiling cloud, holding a sign"),
            text((sx, sy + round((sh - size * 1.2) / 2), sw, round(size * 1.3)), words, size, HEAD, ("Bold",), "Center")]


def mascot(x, y, w, alt="The Cloud Nine mascot, a smiling cloud, waving"):
    mw, mh = img_size("mascot.png")
    return image((x, y, w, round(w * mh / mw)), "mascot.png", alt=alt)


# ---------------------------------------------------------------- the screens

def footer():
    items = [image((0, 984, 1920, 96), "footbar.png")]
    y, h = 1008, 60
    items += glass(16, y, 140, h, "Back", ["Back"], key="Backspace", tip="The screen before this one")
    items += glass(166, y, 226, h, "F2 Main menu", ['Goto("main")'], key="F2")
    items.append(If("user.approved and not session.guest",
                    glass(402, y, 150, h, "F3 Mail", ['Goto("mail")'], key="F3"),
                    glass_off(402, y, 150, h, "F3 Mail")))
    items += glass(562, y, 246, h, "F4 Who's online", ['Goto("whos_online")'], key="F4")
    items += glass(818, y, 290, h, "F5 Chat with admin", ["ChatWithAdmin"], key="F5", tip="Ask {bbs.admin} to chat")
    items.append(text((1120, 1004, 560, 34), "{user.username}", 24, INK, ("Bold",), "Right"))
    items.append(text((1120, 1040, 560, 30), "on for {session.minutes_on} min · {session.time_left}", 21, SOFT, (),
                      "Right"))
    items += glass(1698, y, 206, h, "F10 Sign out", ['Goto("sign_out")'], color="red", key="F10")
    body = []

    def add(x):
        if isinstance(x, list):
            for i in x:
                add(i)
        else:
            body.append("        " + x + ",")
    add(items)
    ron = ("// A shared part, not a screen of its own: other screens Include(\"parts/footer\").\n"
           "// The glass bar along the bottom of every screen for members who are signed in.\n"
           "Screen(\n    format: 1,\n    background: Solid(\"black\"),\n    items: [\n" + "\n".join(body) +
           "\n    ],\n)\n")
    d = os.path.join(OUT, "parts", "footer.screen")
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "screen.ron"), "w", encoding="utf-8") as f:
        f.write(ron)


def sign_in():
    items = [
        # The torn strip under the lettering, with the board's numbers on it.
        strip(90, 852, 1080, 150),
        text((150, 884, 960, 40), "a TheaBBS board above the clouds", 32, HEAD, ("Bold",), "Center"),
        text((150, 930, 960, 36), "{bbs.users:count(member)} · {bbs.online} online now · {bbs.visits_today:count(visit)} today",
             25, INK, (), "Center"),
        If("bbs.guests", [paper(1250, 130, 640, 800)], [paper(1250, 130, 640, 720)]),
        text((1320, 186, 500, 56), "Sign in", 46, HEAD, ("Bold",)),
        text((1320, 246, 500, 60), "Welcome back! Type your username and password.", 23, SOFT, (), wrap=True),
        text((1320, 304, 500, 34), "Username", 26, INK, ("Bold",)),
        'Field(id: "handle", rect: (1320, 342, 500, 56), kind: Text(max: 24), label: "Your username", required: true)',
        text((1320, 416, 500, 34), "Password", 26, INK, ("Bold",)),
        'Field(id: "password", rect: (1320, 454, 500, 56), kind: Password, label: "Your password", required: true)',
        'Field(id: "remember", rect: (1320, 528, 360, 46), kind: Check, label: "Remember this computer")',
        If("form.error != blank", [text((1320, 582, 500, 54), "{form.error}", 21, ERR, ("Bold",), wrap=True)]),
        glass(1316, 640, 508, 78, "Sign in", ['Submit(to: "sign_in")'], color="green",
              tip="Sign in with your username and password", size=30),
        glass(1316, 730, 508, 70, "New member? Join", ['Goto("new_member")'], tip="Join this board"),
        If("bbs.guests", glass(1316, 812, 508, 62, "Visit as a guest", ['Submit(to: "guest")'],
                               tip="Look around without an account")),
    ]
    write("sign_in", "The first screen of a visit: the Cloud Nine sky with its lettering, and the form on torn paper.",
          "bg-signin.jpg", items, include_footer=False)


def welcome():
    items = [
        bubble(24, 150, 470, 300),
        If("session.new_member or session.guest or user.visits <= 1",
           [text((60, 186, 400, 150), "Welcome, {user.username}!", 42, HEAD, ("Bold",), "Center", wrap=True)],
           [text((60, 186, 400, 150), "Welcome back, {user.username}!", 42, HEAD, ("Bold",), "Center", wrap=True)]),
        mascot(40, 470, 430),
        paper(1476, 200, 430, 590),
        text((1526, 250, 340, 50), "Good to see you", 32, HEAD, ("Bold",)),
        If("session.guest",
           [text((1526, 306, 340, 120), "You are visiting as a guest: look around, and join when you like.", 25,
                 INK, (), wrap=True)],
           [If("session.new_member or user.visits <= 1",
               [text((1526, 306, 340, 120), "This is your first visit. Make yourself at home.", 25, INK, (), wrap=True)],
               [text((1526, 306, 340, 120), "Visit number {user.visits}\nLast time {user.last_visit_at:relative}", 25,
                     INK, (), wrap=True)])]),
        If("session.expired", [text((1526, 430, 340, 80), "Your membership has run out: ask the admin to renew it.", 23,
                                    ERR, ("Bold",), wrap=True)]),
        *glass(1522, 520, 348, 84, "Continue", ["Home"], color="green", key="C", tip="On to the board", size=32),
        text((1526, 614, 340, 60), "Goes on by itself after 20 seconds", 21, SOFT, ("Italic",), "Center", wrap=True),
        If("session.new_mail", glass(1522, 680, 348, 70, "You have mail!", ["Mail"], color="red", key="M",
                                     tip="{user.new.mail:count(new letter)}", label="You have mail")),
    ]
    write("welcome", "After signing in: the mascot says hello under the Cloud Nine lettering. Goes on by itself to\n"
          "the board's home screen (`home` in thea-server.toml) after 20 seconds.", "bg-welcome.jpg", items)


def main_menu():
    P = (36, 140, 1420, 840)
    gap = 36
    x0 = P[0] + (P[2] - (5 * TILE_W + 4 * gap)) // 2
    xs = [x0 + i * (TILE_W + gap) for i in range(5)]
    r1, r2 = 262, 590
    items = [paper(*P),
             text((P[0] + 70, 184, P[2] - 140, 50), "Where to today, {user.username}?", 38, HEAD, ("Bold",), "Center")]
    items += tile(xs[0], r1, "forums", "Forums", ['Goto("forums")'], key="F", tip="Talk with the other members (key F)",
                  badge=("user.new.messages > 0", "{user.new.messages} new"))
    items.append(If("user.approved",
                    tile(xs[1], r1, "files", "Files", ['Goto("files")'], key="I",
                         tip="Pictures, songs, videos and documents (key I)",
                         badge=("user.new.files > 0", "{user.new.files} new")),
                    [If("not bbs.hide_locked", tile_off(xs[1], r1, "files", "Files", "after approval"))]))
    items.append(If("user.approved and not session.guest",
                    tile(xs[2], r1, "mail", "Mail", ['Goto("mail")'], key="M",
                         tip="Private mail, end-to-end encrypted (key M)",
                         badge=("user.new.mail > 0", "{user.new.mail} new")),
                    [If("not bbs.hide_locked",
                        [If("session.guest", tile_off(xs[2], r1, "mail", "Mail", "for members"),
                            tile_off(xs[2], r1, "mail", "Mail", "after approval"))])]))
    items.append(If("user.approved and not session.guest",
                    tile(xs[3], r1, "chat", "Chat", ['Goto("chat")'], key="C", tip="Chat rooms and chat requests (key C)"),
                    [If("not bbs.hide_locked",
                        [If("session.guest", tile_off(xs[3], r1, "chat", "Chat", "for members"),
                            tile_off(xs[3], r1, "chat", "Chat", "after approval"))])]))
    items += tile(xs[4], r1, "people", "Who's online", ['Goto("whos_online")'], key="W",
                  tip="Who else is here right now (key W)", sub="{bbs.online} here now")
    items += tile(xs[0], r2, "documents", "House rules", ['Document(name: "rules", title: "House rules")'], key="R",
                  tip="Read the rules (key R)")
    items += tile(xs[1], r2, "news", "News", ['Document(name: "announcements", title: "Announcements")'], key="N",
                  tip="Announcements from the admin (key N)")
    items.append(If("flag.games",
                    tile(xs[2], r2, "games", "Games corner", ['Goto("games")'], key="G",
                         tip="Trivia, cards, a daily puzzle and the board's poll (key G)"),
                    [If("session.guest", tile_off(xs[2], r2, "games", "Games corner", "for members"),
                        tile_off(xs[2], r2, "games", "Games corner", "turn it on in Settings"))]))
    items.append(If("not session.guest",
                    tile(xs[3], r2, "settings", "Settings", ['Goto("settings")'], key="E",
                         tip="Your settings: games, two-step sign-in, about you (key E)"),
                    tile_off(xs[3], r2, "settings", "Settings", "for members")))
    items += tile(xs[4], r2, "signout", "Sign out", ['Goto("sign_out")'], key="S", tip="Leave the board (key S)")
    items.append(If("not user.approved",
                    [text((P[0] + 70, 888, P[2] - 140, 70),
                          "Welcome aboard! {bbs.admin} will look at your account soon; Files, Mail and Chat open then, "
                          "without signing in again.", 23, OFF, ("Bold",), "Center", wrap=True)]))
    # Go Words: type "games", "rules" or "home" to jump straight there.
    items.append(If("user.approved and not session.guest",
                    ['Generated(plugin: "go_words", args: "box %d 900 760")' % (P[0] + 70)]))
    items.append(If("user.may.admin.settings",
                    glass(P[0] + P[2] - 330, 896, 270, 60, "Admin notes", ['Document(name: "admin", title: "Admin notes")'],
                          color="green", key="A", tip="Notes for the admin: running the board with thea-admin")))
    # The right-hand column: today's numbers on a sticky note, and the mascot with a sign.
    items += menu_note(1486, 132, 420, 390, "Today", "{bbs.online:count(person, people)} online\n"
                       "{bbs.visits_today:count(visit)} today\n{bbs.users:count(member)} in all\n"
                       "{date.weekday}, {time.now}")
    items += mascot_sign(1500, 520, 400, "Hi, {user.username}!", 30)
    write("main", "The main menu: ten glossy tiles on torn paper over the sky, and the Go Words box\n"
          "(type a word such as games, files or home.com to jump there). Until the admin approves a new member\n"
          "(join mode approval), Files, Mail and Chat show grayed, or not at all if the admin hides locked\n"
          "things (thea-admin locked hide: bbs.hide_locked).", "bg-sky.jpg", [header("main", "Main menu"), items])


def section(name, comment, bg, title_key, title, heading, intro, tiles, cols, note_title, note_body, extra=(),
            right_buttons=()):
    """A screen of tiles on a paper panel, with a sticky note and buttons on the right."""
    P = (36, 140, 1420, 840)
    rows = (len(tiles) + cols - 1) // cols
    gap = (P[2] - 120 - cols * TILE_W) // max(1, cols - 1) if cols > 1 else 0
    gap = min(gap, 150)
    items = [header(title_key, title), paper(*P),
             text((P[0] + 80, 178, P[2] - 160, 50), heading, 38, HEAD, ("Bold",)),
             text((P[0] + 80, 232, P[2] - 160, 70), intro, 25, INK, (), wrap=True)]
    k = 1.0 if len(tiles) > 2 else 1.4
    tw = round(TILE_W * k)
    if k > 1:
        gap = 220
    top = 330 if rows == 2 else 430
    rowgap = 316
    for i, t in enumerate(tiles):
        r, c = divmod(i, cols)
        n_in_row = min(cols, len(tiles) - r * cols)
        width = n_in_row * tw + (n_in_row - 1) * gap
        x = P[0] + (P[2] - width) // 2 + c * (tw + gap)
        TILE_K[0] = k
        items += t(x, top + r * rowgap)
        TILE_K[0] = 1.0
    items += extra
    items += menu_note(1486, 132, 420, 420, note_title, note_body)
    y = 580
    for b in right_buttons:
        items += b(1490, y)
        y += 92
    items += glass(1490, y, 412, 76, "Main menu", ['Goto("main")'], key="F2", tip="Back to the main menu",
                   color="green")
    if y < 700:
        items.append(mascot(1560, 730, 300))
    write(name, comment, bg, items)


def forums():
    def T(icon, forum, title, sub, key):
        return lambda x, y: tile(x, y, icon, title, [f'OpenForums(forum: {q(forum)}, title: {q(title)})'], key=key,
                                 tip=f"{sub} (key {key})", sub=sub)
    tiles = [T("forums", "main", "General chat", "Say hello, tell us about your day", "G"),
             T("cloud", "skies", "Cloud Watching", "Clouds, skies and weather", "W"),
             T("music", "music", "Music Lounge", "Listening, playing, making", "L"),
             T("pictures", "pixels", "Pixel Gallery", "Pictures and pixel art", "P"),
             T("settings", "tech", "Tech Talk", "Computers old and new", "T"),
             T("transfers", "swap", "Swap Meet", "Trade and give away", "M")]
    section("forums", "The forums: a tile for each of Cloud Nine's six forums (OpenForums opens one forum).",
            "bg-meadow.jpg", "forums", "Forums", "Pick a forum",
            "{user.new.messages:count(unread message)} waiting for you. Forums are open to every member.",
            tiles, 3, "Be kind!", "Stay roughly on topic: clouds in Cloud Watching, songs in the Music Lounge, "
            "trades in the Swap Meet.",
            right_buttons=[lambda x, y: glass(x, y, 412, 76, "Search the forums", ["Search"], key="S",
                                              tip="Find a message")])


def files():
    def L(icon, forum, title, sub, key):
        return lambda x, y: tile(x, y, icon, title, [f'OpenLibraries(forum: {q(forum)}, title: {q(title)})'],
                                 key=key, tip=f"{sub} (key {key})", sub=sub)
    tiles = [L("files", "main", "Board files", "The board's own library", "B"),
             L("pictures", "pixels", "Cloud pictures", "In the Pixel Gallery", "P"),
             L("music", "music", "Songs", "In the Music Lounge", "O"),
             L("video", "skies", "Sky videos", "In Cloud Watching", "V"),
             L("documents", "tech", "Documents", "Guides, in Tech Talk", "D"),
             lambda x, y: tile(x, y, "upload", "Upload a file", ['Upload("uploads")'], key="U",
                               tip="The admin checks files before others see them (key U)",
                               sub="Checked by the admin first"),
             lambda x, y: tile(x, y, "search", "Search", ["Search"], key="S", tip="Search for a file (key S)",
                               sub="Files, messages, people"),
             lambda x, y: tile(x, y, "transfers", "Transfers", ["Transfers"], key="T",
                               tip="Your download and upload queue (key T)", sub="Your download queue")]
    section("files", "The file libraries: the board's own, and the four that hang under other forums (Cloud pictures\n"
            "under the Pixel Gallery, Songs under the Music Lounge, Sky videos under Cloud Watching,\n"
            "Documents under Tech Talk). OpenLibraries opens one forum's libraries.",
            "bg-water.jpg", "files", "Files", "The file libraries",
            "{bbs.files:count(file)} in the libraries, {user.new.files} new since your last visit.",
            tiles, 4, "Downloads", "Files you can still download today: {user.left.download_files}.\n\n"
            "New files and Search cover every library you may see.")


def chat():
    def R(icon, room, title, sub, key):
        return lambda x, y: tile(x, y, icon, title, [f'Chat({q(room)})'], key=key, tip=f"{sub} (key {key})", sub=sub)
    tiles = [R("chat", "lobby", "Lobby", "Say hello, stay a while", "L"),
             R("cloud", "cafe", "Cloud Nine Café", "Coffee, tea and cloud talk", "C"),
             R("music", "music", "Music Lounge", "Now playing: whatever you like", "U"),
             R("games", "games", "Games room", "Game talk and trivia nights", "G"),
             lambda x, y: tile(x, y, "people", "Invite someone", ["ChatWithMember"], key="I",
                               tip="Invite another member to a private chat (key I)", sub="A private chat"),
             lambda x, y: tile(x, y, "help", "Ask the admin", ["ChatWithAdmin"], key="A",
                               tip="{bbs.admin} answers when available (key A)", sub="{bbs.admin} answers when free")]
    section("chat", "Chat rooms and chat requests (content.md §5): the Lobby, the Cloud Nine Café, the Music Lounge\n"
            "and the Games room, private chats and the admin.", "bg-sky.jpg", "chat", "Chat", "Pull up a cloud",
            "{bbs.online:count(person, people)} online. Rooms are open to every member; private chats are "
            "end-to-end encrypted.", tiles, 3, "Rooms",
            "Rooms keep their last lines, so you can see what you missed.\n\nPrivate chats are seen only by the two "
            "of you.")


def mail():
    tiles = [lambda x, y: tile(x, y, "mail", "Open my mail", ["Mail"], key="O", tip="Your letters (key O)",
                               sub="{user.new.mail:count(new letter)}"),
             lambda x, y: tile(x, y, "documents", "Write to the admin", ['WriteMail("{bbs.admin}")'], key="A",
                               tip="A new letter to {bbs.admin} (key A)", sub="A new letter to {bbs.admin}")]
    section("mail", "Mail (content.md §2, e2e.md).", "bg-sky-soft.jpg", "mail", "Mail", "Your mailbox",
            "You have {user.new.mail:count(new letter)}. Private mail is end-to-end encrypted: only you and the "
            "people you write to can read it, not even the admin.", tiles, 2, "Sealed",
            "Your letters are locked with keys only your terminal holds.\n\nWrite to anyone: their username is "
            "enough.")


def whos_online():
    tiles = [lambda x, y: tile(x, y, "people", "Show the list", ["WhosOnline"], key="S",
                               tip="Who is on, and what they are doing (key S)", sub="{bbs.online:count(person, people)} on now"),
             lambda x, y: tile(x, y, "chat", "Invite to chat", ["ChatWithMember"], key="I",
                               tip="Invite someone to a private chat (key I)", sub="A private chat")]
    section("whos_online", "Who is on (content.md §6).", "bg-night.jpg", "whos_online", "Who's online", "Who's here?",
            "On {bbs.name} right now: {bbs.online:count(person, people)}. The list shows each member's username, what they "
            "are doing and how long they have been on.", tiles, 2, "Say hi!",
            "Someone in a chat room? Join them there.\n\nOr invite them to a private chat.")


def games():
    items = [header("games", "Games corner")]
    # Three games on paper, on the left, one to a row: trivia, Five Tricks and Daily Code.
    items += [paper(36, 140, 900, 840)]
    rows = [
        ("trivia", "icon-trivia.png", "Trivia", "Everyone plays together",
         "The same question to all, a clock, and points for being right and quick.",
         "trivia.playing != blank", "Playing now: {trivia.playing}",
         "Your points: {trivia.points} · won {trivia.wins}", "Play trivia", "P"),
        ("tricks", "icon-tricks.png", "Five Tricks", "Cards for two to four",
         "Deal in for a stake of credits; highest card takes each trick, most tricks take the pot.",
         "tricks.playing != blank", "At the table: {tricks.playing}",
         "Games you won: {tricks.wins}", "Play Five Tricks", "V"),
        ("daily_code", "icon-daily.png", "Daily Code", "A new lock every day",
         "Eight tries at today's four-digit code, with clues after each. Days in a row build a streak.",
         "daily_code.streak != blank", "",
         "Your streak: {daily_code.streak} · points {daily_code.score}", "Try today's code", "D"),
    ]
    for i, (name, icon, title, sub, about, live, now, mine, play, key) in enumerate(rows):
        y = 176 + i * 266
        # Daily Code has a screen of its own, where it plays in a box.
        opens = 'Goto("daily_code")' if name == "daily_code" else f'Plugin(name: "{name}")'
        if i:
            items.append(f'Line(points: [(96, {y - 22}), (876, {y - 22})], pen: Pen(color: "#c9d6e3", width: 2))')
        items += [image((76, y + 6, 120, 120), icon, alt=""),
                  text((220, y, 640, 52), title, 40, HEAD, ("Bold",)),
                  text((220, y + 52, 640, 34), sub, 23, SOFT, ("Italic",)),
                  text((220, y + 92, 640, 64), about, 22, INK, (), wrap=True)]
        lines = [l for l in (now, mine) if l]
        shown = [text((220, y + 166 + 30 * k, 400, 30), l, 21, HEAD if k == 0 and now else INK,
                      ("Bold",) if k == 0 and now else ()) for k, l in enumerate(lines)]
        if mine:
            # A guest has no points of their own: only the first line, if it isn't theirs.
            shown = [shown[0]] if now else []
            shown.append(If("not session.guest", [text((220, y + 166 + (30 if now else 0), 400, 30), mine, 21,
                                                       INK)]))
        items.append(If(live,
                        [*shown,
                         *glass(630, y + 164, 250, 64, play, [opens], color="green", key=key,
                                tip="Plays it right on the screen" if name == "daily_code"
                                else "Opens the game in its own window", size=24)],
                        [text((220, y + 166, 640, 60), f"{title} is not running on this board just now.", 22,
                              OFF, (), wrap=True)]))
    # The poll on dark glass, on the right: the poll add-on draws in white.
    items += [darkglass(976, 140, 920, 840),
              image((1030, 190, 120, 120), "icon-poll.png", alt=""),
              text((1170, 210, 680, 60), "The poll", 46, "white", ("Bold",), shadow=(2, "#001a40")),
              text((1170, 270, 680, 40), "One vote each; results as they come in", 24, "#c0e4ff", ("Italic",)),
              'Generated(plugin: "poll", args: "1040 360 790")']
    write("games", "The games corner: trivia, Five Tricks, Daily Code and the poll, the sample add-ons. Members\n"
          "reach it from the main menu "
          "once they turn the games corner on in their settings.", "bg-meadow.jpg", items)


DAILY_HEAD = """Screen(
    format: 1,
    title: "Daily Code",
    background: Solid("black"),
    transition: Fade,
    menus: [
        Menu(title: "&Board", items: [
            Item(text: "&Main menu", actions: [Goto("main")]),
            Item(text: "&Back", actions: [Back]),
            Item(text: "&Games corner", actions: [Goto("games")]),
            Separator,
            Item(text: "Sign &out", actions: [Goto("sign_out")]),
        ]),
    ],
"""


def daily_code():
    """Daily Code played right on the screen (D-119): the add-on's window in a box."""
    items = [header("daily", "Daily Code"), darkglass(36, 140, 1300, 840),
             # Under the box: seen only when the add-on isn't running (its panel is shaded).
             If("daily_code.streak == blank",
                [text((120, 520, 1130, 80), "Daily Code is not running on this board just now.", 34,
                      "white", (), "Center", shadow=(2, "#001a40"))]),
             'AddOn(rect: (197, 180, 977, 760), name: "daily_code")']
    x = 1436
    items += [paper(1376, 140, 510, 840),
              image((x, 190, 96, 96), "icon-daily.png", alt=""),
              text((x + 116, 206, 320, 60), "How to play", 36, HEAD, ("Bold",)),
              text((x, 310, 400, 260), "Today's lock has a four-digit code, no digit twice. Type a guess with "
                   "the keys or the buttons and press Try it. After each try the lock tells you how many digits "
                   "are right and in the right place, and how many are in the code but somewhere else. Eight "
                   "tries; fewer score more.", 22, INK, (), wrap=True),
              If("not session.guest",
                 [text((x, 600, 400, 34), "Your streak: {daily_code.streak} days", 24, HEAD, ("Bold",)),
                  text((x, 638, 400, 34), "Your points: {daily_code.score}", 22, INK)]),
              text((x, 680, 400, 34), "Best today: {daily_code.today_best}", 22, INK),
              text((x, 730, 400, 110), "Going elsewhere? The small window button on the game takes it into a "
                   "window of its own, so you can keep playing.", 20, SOFT, ("Italic",), wrap=True),
              *glass(x, 860, 400, 64, "Back to the games", ['Goto("games")'], key="G",
                     tip="The games corner (key G)")]
    write("daily_code", "Daily Code, played right on the screen: the add-on's window in a box (D-119). Members\n"
          "reach it from the games corner.", "bg-meadow.jpg", items, head=DAILY_HEAD)


def panel_head(x, y, icon, title):
    return [image((x, y, 76, 76), f"icon-{icon}.png", alt=""),
            text((x + 92, y + 12, 600, 50), title, 36, HEAD, ("Bold",))]


def settings():
    A, B = (36, 140, 930, 420), (956, 140, 930, 420)
    C, D = (36, 556, 930, 430), (956, 556, 930, 430)
    items = [header("settings", "Your settings")]
    # Games
    x, y = A[0] + 60, A[1] + 44
    items += [paper(*A), *panel_head(x, y, "games", "Games"),
              text((x, y + 92, 800, 80), "Turn it on for a Games corner on the main menu: trivia, cards and a daily "
                   "puzzle, and the board's poll.", 24, INK, (), wrap=True),
              If("flag.games",
                 [text((x, y + 190, 400, 50), "Games corner: on", 34, OK, ("Bold",)),
                  *glass(x + 420, y + 182, 360, 66, "Turn games off", ['ClearFlag("games")'], key="G")],
                 [text((x, y + 190, 400, 50), "Games corner: off", 34, OFF, ("Bold",)),
                  *glass(x + 420, y + 182, 360, 66, "Turn games on", ['SetFlag("games")'], color="green", key="G")])]
    # Two-step sign-in
    x, y = B[0] + 60, B[1] + 44
    items += [paper(*B), *panel_head(x, y, "settings", "Two-step sign-in"),
              text((x, y + 92, 800, 90), "The board asks for a six-digit code from an app on your phone after your "
                   "password, so a stolen password alone is not enough.", 24, INK, (), wrap=True),
              If("user.two_step",
                 [text((x, y + 190, 800, 50), "Two-step sign-in is on", 34, OK, ("Bold",)),
                  text((x, y + 240, 800, 60), "Lost your phone? Ask {bbs.admin} to turn it off for you.", 23, SOFT,
                       (), wrap=True)],
                 [text((x, y + 190, 420, 50), "It is off", 34, OFF, ("Bold",)),
                  *glass(x + 420, y + 182, 360, 66, "Turn two-step on", ['Goto("totp_setup")'], color="green",
                         key="T")])]
    # About you
    x, y = C[0] + 60, C[1] + 40
    items += [paper(*C), *panel_head(x, y, "people", "About you"),
              text((x, y + 88, 380, 32), "Where you are", 23, INK, ("Bold",)),
              'Field(id: "location", rect: (%d, %d, 380, 50), kind: Text(max: 40), label: "A town, a state or a country", '
              'value: "{user.location}")' % (x, y + 122),
              text((x + 400, y + 88, 410, 32), "A line about you", 23, INK, ("Bold",)),
              'Field(id: "about", rect: (%d, %d, 410, 50), kind: Text(max: 160), label: "What you like, what you do", '
              'value: "{user.about}")' % (x + 400, y + 122),
              If("form.error != blank", [text((x, y + 182, 810, 44), "{form.error}", 21, ERR, ("Bold",), wrap=True)]),
              *glass(x - 4, y + 236, 260, 68, "Save", ['Submit(to: "profile")'], color="green"),
              *glass(x + 270, y + 236, 540, 68, "More about you…", ["Profile"],
                     tip="Everything members may know about you, and what only the admin sees", key="Y",
                     label="More about you")]
    # Your sign-in
    x, y = D[0] + 60, D[1] + 40
    items += [paper(*D), *panel_head(x, y, "signout", "Your sign-in"),
              *glass(x + 430, y + 8, 380, 64, "Change your password", ['Goto("password")'], key="P"),
              If("user.remembered == 0",
                 [text((x, y + 100, 810, 60), "No computer remembers you: each one asks for your password.", 24, INK,
                       (), wrap=True)],
                 [text((x, y + 92, 810, 34), "Computers that remember you, newest first:", 23, INK, ("Bold",)),
                  text((x, y + 128, 810, 110), "{user.remembered.list}", 21, SOFT, (), wrap=True),
                  If("session.remembered",
                     [*glass(x - 4, y + 250, 400, 64, "Forget the others", [
                         'Confirm(text: "Forget every other computer? Each asks for your password next time.", '
                         'yes: [Submit(to: "forget_computers")])'], tip="This computer stays remembered", key="O"),
                      *glass(x + 410, y + 250, 400, 64, "Forget this one too", ['Submit(to: "forget_this_computer")'],
                             color="red", tip="Every computer asks for your password next time", key="F")],
                     [*glass(x - 4, y + 250, 400, 64, "Forget them all", [
                         'Confirm(text: "Forget every computer that remembers you? Each asks for your password next '
                         'time.", yes: [Submit(to: "forget_computers")])'],
                         tip="Every computer asks for your password next time", key="A")])])]
    write("settings", "Members' own settings: the games flag, two-step sign-in, where they are and a line about them,\n"
          "their password and the computers that remember them.", "bg-sky-soft.jpg", items)


def sign_out():
    items = [header("sign_out", "Sign out"),
             text((60, 200, 1160, 160), "Thanks for visiting, {user.username}!", 92, "white", (), "Center", wrap=True,
                  shadow=(4, "#1a1040"), face="script"),
             text((60, 420, 1160, 50), "You were on for {session.minutes_on:count(minute)}. Come back soon!", 34,
                  "white", ("Bold",), "Center", shadow=(2, "#1a1040")),
             *glass(200, 560, 420, 90, "Sign out now", ["SignOut"], color="red", key="S", size=32),
             *glass(660, 560, 420, 90, "Stay a while", ["Back"], key="W", size=32),
             *mascot_sign(1300, 300, 540, "Bye for now!", 38)]
    write("sign_out", "Saying goodbye under the evening sky. SignOut asks once more before it ends the session.",
          "bg-night.jpg", items)


def small_notice(name, comment, title_key, title, heading, body, buttons, sign_words, bg="bg-sky-soft.jpg",
                 include_footer=False):
    items = [header(title_key, title), paper(140, 250, 1000, 560),
             text((220, 320, 840, 60), heading, 44, HEAD, ("Bold",)),
             text((220, 400, 840, 180), body, 28, INK, (), wrap=True)]
    x = 216
    for (cap, acts, color, key) in buttons:
        items += glass(x, 640, 400, 80, cap, acts, color=color, key=key, size=28)
        x += 430
    items += mascot_sign(1240, 300, 560, sign_words, 44)
    write(name, comment, bg, items, include_footer=include_footer)


def errors():
    small_notice("out_of_time", "Shown when session.out_of_time becomes true. The board signs the member out two minutes\n"
                 "later, or a minute after a chat with the admin ends.", "out_of_time", "Out of time", "Time is up",
                 "You have used all your time for now. Your time comes back at the start of the next period; the "
                 "admin can tell you more.",
                 [("Sign out", ["SignOut"], "red", "S"), ("Ask the admin to chat", ["ChatWithAdmin"], "blue", "A")],
                 "Time's up!")
    small_notice("missing", "Shown in place of a screen that does not exist; the server logs the name.", "missing",
                 "Screen missing", "Nothing here yet", "The screen you asked for is not on this board yet. The admin "
                 "has been told.", [("Back", ["Back"], "blue", "B"), ("Main menu", ['Goto("main")'], "green", "M")],
                 "Oops!")
    small_notice("error", "Shown when a screen cannot be drawn or a handler fails.", "error", "Something went wrong",
                 "Sorry!", "Something went wrong on the board. It has been logged for the admin. Please try again.",
                 [("Back", ["Back"], "blue", "B"), ("Main menu", ['Goto("main")'], "green", "M")], "Oh dear!")


def form_panel(x, y, w, h, heading, intro):
    return [paper(x, y, w, h), text((x + 70, y + 56, w - 140, 56), heading, 42, HEAD, ("Bold",)),
            text((x + 70, y + 118, w - 140, 80), intro, 24, SOFT, (), wrap=True)]


def totp():
    x, w = 610, 700
    items = [header("two_step", "Two-step sign-in"), *form_panel(x, 220, w, 600, "Your code",
             "Open the authenticator app on your phone and type the six-digit code it shows for {bbs.name}."),
             image((x + 70, 440, 110, 110), "icon-settings.png", alt=""),
             'Field(id: "code", rect: (%d, 460, 320, 70), kind: Text(max: 6), label: "123456", required: true)' % (x + 210),
             If("form.error != blank", [text((x + 70, 560, w - 140, 60), "{form.error}", 22, ERR, ("Bold",), wrap=True)]),
             *glass(x + 66, 640, 270, 76, "Check", ['Submit(to: "totp")'], color="green", size=28),
             *glass(x + 364, 640, 270, 76, "Cancel", ['Goto("sign_in")'], key="N", size=28),
             *mascot_sign(1400, 420, 440, "Almost there!", 30)]
    write("totp", "Two-step sign-in (accounts.md §2, D-18). The handler is the built-in totp.", "bg-sky.jpg", items,
          include_footer=False)


def totp_setup():
    x, w = 300, 1320
    items = [header("two_step", "Two-step sign-in"), paper(x, 140, w, 840),
             text((x + 70, 190, w - 140, 56), "Set up two-step sign-in", 42, HEAD, ("Bold",)),
             text((x + 70, 252, w - 140, 80), "Scan the code with an authenticator app on your phone, then type the "
                  "six-digit code it shows. From then on the board asks for a code when you sign in.", 24, INK, (),
                  wrap=True),
             'Rect(rect: (%d, 350, 420, 420), pen: Some(Pen(color: "#7fb8e8", width: 2)), fill: Solid("white"))' % (x + 80),
             'Generated(plugin: "totp_qr", args: "%d 360 400 400")' % (x + 90),
             text((x + 560, 360, 680, 40), "Or type this key into the app:", 25, INK, ("Bold",)),
             text((x + 560, 404, 680, 80), "{totp.secret}", 26, HEAD, (), wrap=True, face="mono"),
             text((x + 560, 520, 680, 36), "The code from the app", 25, INK, ("Bold",)),
             'Field(id: "code", rect: (%d, 562, 320, 66), kind: Text(max: 6), label: "123456", required: true)' % (x + 560),
             If("form.error != blank", [text((x + 560, 640, 680, 70), "{form.error}", 21, ERR, ("Bold",), wrap=True)]),
             *glass(x + 556, 820, 340, 78, "Turn it on", ['Submit(to: "totp_setup")'], color="green", size=28),
             If("user.username == blank",
                glass(x + 920, 820, 300, 78, "Sign out", ["SignOut"], color="red", size=28),
                glass(x + 920, 820, 300, 78, "Not now", ["Back"], size=28))]
    write("totp_setup", "Setting up two-step sign-in (accounts.md §2): after the password when the board requires it,\n"
          "or from the settings for a member who wants it. Before sign-in is finished, user.* is blank.",
          "bg-sky-soft.jpg", items, include_footer=False)


def change_password():
    x, w = 560, 800
    items = [header("new_password", "New password"), *form_panel(x, 190, w, 720, "Choose a new password",
             "The admin gave you a temporary password. Choose your own before you go on."),
             text((x + 70, 400, w - 140, 34), "New password", 26, INK, ("Bold",)),
             'Field(id: "password", rect: (%d, 438, %d, 56), kind: Password, label: "At least 10 characters", required: true)' % (x + 70, w - 140),
             text((x + 70, 512, w - 140, 34), "New password again", 26, INK, ("Bold",)),
             'Field(id: "password2", rect: (%d, 550, %d, 56), kind: Password, label: "The same again", required: true)' % (x + 70, w - 140),
             If("form.error != blank", [text((x + 70, 620, w - 140, 70), "{form.error}", 22, ERR, ("Bold",), wrap=True)]),
             *glass(x + 66, 730, 320, 78, "Save", ['Submit(to: "change_password")'], color="green", size=28),
             *glass(x + w - 386, 730, 320, 78, "Sign out", ["SignOut"], color="red", size=28)]
    write("change_password", "A sign-in step after the admin set a temporary password (protocol.md §5).",
          "bg-sky-soft.jpg", items, include_footer=False)


def password():
    x, w = 560, 800
    items = [header("password", "Your password"), *form_panel(x, 150, w, 820, "Change your password",
             "Other computers that remember you will ask for the new one; this one carries on."),
             text((x + 70, 350, w - 140, 34), "Your password now", 26, INK, ("Bold",)),
             'Field(id: "current", rect: (%d, 388, %d, 56), kind: Password, label: "The one you sign in with", required: true)' % (x + 70, w - 140),
             text((x + 70, 462, w - 140, 34), "New password", 26, INK, ("Bold",)),
             'Field(id: "password", rect: (%d, 500, %d, 56), kind: Password, label: "At least 10 characters", required: true)' % (x + 70, w - 140),
             text((x + 70, 574, w - 140, 34), "New password again", 26, INK, ("Bold",)),
             'Field(id: "password2", rect: (%d, 612, %d, 56), kind: Password, label: "The same again", required: true)' % (x + 70, w - 140),
             If("form.error != blank", [text((x + 70, 680, w - 140, 70), "{form.error}", 22, ERR, ("Bold",), wrap=True)]),
             *glass(x + 66, 790, 320, 78, "Save", ['Submit(to: "change_password")'], color="green", size=28),
             *glass(x + w - 386, 790, 320, 78, "Cancel", ["Back"], size=28)]
    write("password", "A member changes their own password: the one in use first, then the new one twice.",
          "bg-sky-soft.jpg", items)


def new_member():
    P = (36, 140, 1150, 850)
    x = P[0] + 70
    items = [header("join", "Join the board"), paper(*P),
             text((x, 186, 1000, 56), "New member", 42, HEAD, ("Bold",)),
             If('bbs.join_mode == "closed"',
                [text((x, 270, 1000, 300), "This board is not taking new members just now. If you know the admin, "
                      "ask them to make you an account.", 32, INK, (), wrap=True),
                 *glass(x + 260, 860, 480, 76, "Back to sign in", ['Goto("sign_in")'], size=28)],
                [text((x, 246, 1010, 80), "Pick a username: 2 to 24 letters A to Z (no accents), digits, spaces, _ - "
                      "or ., starting with a letter. Only your username is required.", 23, SOFT, (), wrap=True),
                 text((x, 340, 490, 34), "Username", 26, INK, ("Bold",)),
                 'Field(id: "handle", rect: (%d, 378, 490, 56), kind: Text(max: 24), label: "Username", required: true)' % x,
                 text((x + 520, 340, 490, 34), "Real name (optional)", 26, INK, ("Bold",)),
                 'Field(id: "real_name", rect: (%d, 378, 490, 56), kind: Text(max: 60), label: "Only if you want")' % (x + 520),
                 text((x, 454, 490, 34), "Password", 26, INK, ("Bold",)),
                 'Field(id: "password", rect: (%d, 492, 490, 56), kind: Password, label: "At least 10 characters", required: true)' % x,
                 text((x + 520, 454, 490, 34), "Password again", 26, INK, ("Bold",)),
                 'Field(id: "password2", rect: (%d, 492, 490, 56), kind: Password, label: "The same again", required: true)' % (x + 520),
                 If('bbs.join_mode == "invite"',
                    [text((x, 568, 1010, 34), "Invitation code (this board joins by invitation)", 26, INK, ("Bold",)),
                     'Field(id: "invite", rect: (%d, 606, 490, 56), kind: Text(max: 40), label: "Code", required: true)' % x]),
                 If('bbs.join_mode == "approval"',
                    [text((x, 572, 1010, 90), "You can sign in as soon as you join. The admin looks at new accounts, "
                          "and some parts of the board open up once they have.", 24, HEAD, (), wrap=True)]),
                 'Field(id: "agree", rect: (%d, 690, 560, 48), kind: Check, label: "I agree to the house rules (on the right)", required: true)' % x,
                 If("form.error != blank", [text((x, 748, 1010, 80), "{form.error}", 23, ERR, ("Bold",), wrap=True)]),
                 *glass(x - 4, 840, 490, 84, "Join", ['Submit(to: "new_member")'], color="green", size=32),
                 *glass(x + 516, 840, 490, 84, "Back to sign in", ['Goto("sign_in")'], size=28)]),
             # The house rules on a sticky note.
             note(1206, 150, 690, 820),
             text((1290, 210, 520, 60), "House rules", 44, "#7a4b00", ("Bold",)),
             text((1290, 290, 520, 620), "1. Be kind. Disagree with ideas, not people.\n\n2. No adverts, spam or chain "
                  "letters.\n\n3. Keep it legal, and only upload what you may share.\n\n4. One account each.\n\n"
                  "5. Keep private things private.\n\n6. The admin's word is final.", 27, NOTE_INK, (), wrap=True)]
    write("new_member", "Joining: username, password twice, optional real name and invitation code, and the house\n"
          "rules on a sticky note.", "bg-sky.jpg", items, include_footer=False)


def main():
    if not os.path.isdir(ART):
        sys.exit("gen_screens: run prepare_art.py first (it makes build/art, whose sizes this reads)")
    footer()
    sign_in()
    welcome()
    main_menu()
    forums()
    files()
    chat()
    mail()
    whos_online()
    games()
    daily_code()
    settings()
    sign_out()
    errors()
    totp()
    totp_setup()
    change_password()
    password()
    new_member()
    print(f"gen_screens: wrote the screens in {OUT}")


if __name__ == "__main__":
    main()
