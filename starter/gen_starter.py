"""Writes the starter board's screens (TheaBBS plan step 1.4) as RON.

The output is meant to be read and edited by hand: one screen per package
folder, with comments. Run: python3 -I gen_starter.py <screens dir>

OUT OF DATE: it made the first starter screens in M1. Since then the
screens in starter/screens/ have been edited by hand and are the source;
running this again would undo those edits.
"""
import os
import sys

OUT = sys.argv[1]

# ------------------------------------------------------------------ helpers


def q(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def text(x, y, w, h, s, face="sans", size=28, color="black", style=None, align="Left",
         wrap=False, shadow=None, relief=None, id=None):
    parts = []
    if id:
        parts.append(f"id: {q(id)}")
    parts.append(f"rect: ({x}, {y}, {w}, {h})")
    parts.append(f"text: {q(s)}")
    st = ", ".join(style or [])
    parts.append(f"font: Font(face: {q(face)}, size: (0, {size}), style: [{st}])")
    parts.append(f"color: {q(color)}")
    if align != "Left":
        parts.append(f"align: {align}")
    if wrap:
        parts.append("wrap: true")
    if shadow:
        parts.append(f"shadow: Some(Shadow(depth: {shadow[0]}, color: {q(shadow[1])}))")
    if relief:
        parts.append(f"relief: {relief}")
    return "Text(" + ", ".join(parts) + ")"


def rect(x, y, w, h, fill, pen=None):
    p = f", pen: Some(Pen(color: {q(pen)}))" if pen else ""
    return f"Rect(rect: ({x}, {y}, {w}, {h}){p}, fill: {fill})"


def solid(c):
    return f"Solid({q(c)})"


def linear(x0, y0, x1, y1, *stops):
    st = ", ".join(f"({o}, {q(c)})" for o, c in stops)
    return f"Gradient(Linear(from: ({x0}, {y0}), to: ({x1}, {y1}), stops: [{st}]))"


def bevel(x, y, w, h, light="white", dark="gray", width=2):
    """Windows 3.1 style edges: light top and left, dark bottom and right."""
    r, b = x + w - 1, y + h - 1
    return [
        f"Line(points: [({x}, {b}), ({x}, {y}), ({r}, {y})], pen: Pen(color: {q(light)}, width: {width}))",
        f"Line(points: [({x}, {b}), ({r}, {b}), ({r}, {y})], pen: Pen(color: {q(dark)}, width: {width}))",
    ]


def window(x, y, w, h, title):
    """A silver window with a navy title bar, as on a 1990s desktop."""
    return [
        rect(x + 8, y + 8, w, h, solid("#00000060")),  # drop shadow
        rect(x, y, w, h, solid("silver"), pen="black"),
        *bevel(x + 1, y + 1, w - 2, h - 2),
        rect(x + 6, y + 6, w - 12, 48, linear(x, 0, x + w, 0, (0.0, "navy"), (1.0, "#1084d0"))),
        text(x + 20, y + 12, w - 40, 40, title, size=28, color="white", style=["Bold"]),
    ]


def field(id, x, y, w, kind, label, required=False, h=52):
    r = ", required: true" if required else ""
    return f"Field(id: {q(id)}, rect: ({x}, {y}, {w}, {h}), kind: {kind}, label: {q(label)}{r})"


def button(x, y, w, h, caption, actions, key=None, tip=None, style="Raised", id=None):
    parts = []
    if id:
        parts.append(f"id: {q(id)}")
    parts.append(f"rect: ({x}, {y}, {w}, {h})")
    parts.append(f"style: {style}(caption: {q(caption)})")
    if key:
        parts.append(f"key: Some(Key({q(key)}))")
    if tip:
        parts.append(f"tip: {q(tip)}")
    parts.append(f"actions: [{', '.join(actions)}]")
    return "Button(" + ", ".join(parts) + ")"


def tile(x, y, icon, caption, actions, tip, key):
    """A main-menu tile: a raised panel with a picture, and a hotspot over it."""
    w, h = 400, 300
    return [
        rect(x, y, w, h, solid("silver"), pen="black"),
        *bevel(x + 1, y + 1, w - 2, h - 2, width=3),
        text(x, y + 30, w, 150, icon, face="dingbats", size=120, color="navy", align="Center"),
        text(x, y + 200, w, 60, caption, size=40, style=["Bold"], align="Center"),
        f"Button(rect: ({x}, {y}, {w}, {h}), style: Hotspot, key: Some(Key({q(key)})), tip: {q(tip)}, "
        f"on_hover: Some(Glow), on_press: Some(Darken), actions: [{', '.join(actions)}])",
    ]


def screen(name, title, items, comment, transition="Fade", timers=None, menus=True, background="#000820"):
    lines = [f"// {comment}", "Screen("]
    lines.append("    format: 1,")
    lines.append(f"    title: {q(title)},")
    lines.append(f"    background: Solid({q(background)}),")
    lines.append('    margin: Some(Solid("black")),               // the bands beside the screen on wide or tall windows')
    lines.append(f"    transition: {transition},")
    if timers:
        lines.append("    timers: [")
        for t in timers:
            lines.append(f"        {t},")
        lines.append("    ],")
    if menus:
        lines.append("    menus: [")
        lines.append('        Menu(title: "&Go", items: [')
        lines.append('            Item(text: "&Main menu", actions: [Goto("main")]),')
        lines.append('            Item(text: "&Back", actions: [Back]),')
        lines.append("            Separator,")
        lines.append('            Item(text: "&Forums", actions: [Goto("forums")]),')
        lines.append('            Item(text: "F&iles", actions: [Goto("files")]),')
        lines.append('            Item(text: "Ma&il", actions: [Goto("mail")]),')
        lines.append('            Item(text: "&Chat", actions: [Goto("chat")]),')
        lines.append('            Item(text: "&Who's online", actions: [Goto("whos_online")]),')
        lines.append("            Separator,")
        lines.append('            Item(text: "Sign &out", actions: [Goto("sign_out")]),')
        lines.append("        ]),")
        lines.append("    ],")
    lines.append("    items: [")
    for it in items:
        if it.startswith("//"):
            lines.append(f"        {it}")
        else:
            lines.append(f"        {it},")
    lines.append("    ],")
    lines.append(")")
    d = os.path.join(OUT, f"{name}.screen")
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "screen.ron"), "w") as f:
        f.write("\n".join(lines) + "\n")


def sky():
    """The background used by every screen: a dusk gradient."""
    return rect(0, 0, 1920, 1080, linear(0, 0, 0, 1080, (0.0, "#000820"), (0.6, "#103060"), (1.0, "#204878")))


def banner(subtitle):
    """The top band: board name, page name, date and time."""
    return [
        rect(0, 0, 1920, 130, linear(0, 0, 1920, 0, (0.0, "navy"), (0.5, "#1084d0"), (1.0, "navy"))),
        f"Line(points: [(0, 130), (1920, 130)], pen: Pen(color: \"gold\", width: 3))",
        text(40, 18, 1100, 90, "{bbs.name}", face="logotype", size=72, color="gold", style=["Bold"],
             shadow=(3, "black")),
        text(1000, 22, 880, 40, subtitle, size=34, color="white", style=["Bold"], align="Right"),
        text(1000, 70, 880, 36, "{date.weekday} {date.today} · {time.now}", size=26, color="#c0d8ff",
             align="Right"),
    ]


def footer():
    return ['Include("parts/footer")']


# ------------------------------------------------------------------ shared part

parts_footer = [
    "// The bar along the bottom of every logged-in screen. Edit it here once.",
    rect(0, 1000, 1920, 80, solid("silver"), pen="black"),
    *bevel(1, 1001, 1918, 78),
    button(20, 1012, 220, 56, "Back", ["Back"], key="Backspace", tip="The screen before this one"),
    button(260, 1012, 260, 56, "F2 Main menu", ['Goto("main")'], key="F2"),
    button(540, 1012, 220, 56, "F3 Mail", ['Goto("mail")'], key="F3"),
    button(780, 1012, 260, 56, "F4 Who is on", ['Goto("whos_online")'], key="F4"),
    button(1060, 1012, 260, 56, "F5 Page sysop", ["Page"], key="F5",
           tip="Ask {bbs.admin} to chat"),
    text(1340, 1008, 340, 32, "{user.username} · on for {session.minutes_on} min", size=22, color="black",
         align="Right"),
    text(1340, 1040, 340, 32, "{session.time_left}", size=22, color="black", align="Right"),
    button(1700, 1012, 200, 56, "F10 Log off", ['Goto("sign_out")'], key="F10"),
]
d = os.path.join(OUT, "parts", "footer.screen")
os.makedirs(d, exist_ok=True)
with open(os.path.join(d, "screen.ron"), "w") as f:
    f.write("// A shared part, not a screen of its own: other screens Include(\"parts/footer\").\n")
    f.write('Screen(\n    format: 1,\n    background: Solid("black"),\n    items: [\n')
    for it in parts_footer:
        f.write(f"        {it}\n" if it.startswith("//") else f"        {it},\n")
    f.write("    ],\n)\n")

# ------------------------------------------------------------------ login steps

# Shown when the handler sends the screen back with an error (ISSUES.md #15).
def error_line(x, y, w):
    return (f'If(when: "form.error != blank", then: [ '
            + text(x, y, w, 40, "{form.error}", size=28, color="maroon", style=["Bold"]) + " ])")


screen("login", "Log in", [
    sky(),
    text(0, 120, 1920, 180, "{bbs.name}", face="logotype", size=150, color="gold", style=["Bold"],
         align="Center", shadow=(6, "black")),
    text(0, 300, 1920, 90, "a TheaBBS board", face="script", size=72, color="#ffe0a0", align="Center"),
    *window(610, 430, 700, 460, "Log in"),
    text(650, 510, 620, 36, "Handle", size=28),
    field("handle", 650, 550, 620, "Text(max: 24)", "Your handle", required=True),
    text(650, 620, 620, 36, "Password", size=28),
    field("password", 650, 660, 620, "Password", "Your password", required=True),
    field("remember", 650, 730, 620, "Check", "Remember this computer", h=44),
    error_line(650, 780, 620),
    button(650, 820, 290, 56, "&Log in", ['Submit(to: "sign_in")'], tip="Log in with your handle and password"),
    button(980, 820, 290, 56, "&New user", ['Goto("new_member")'], tip="Join this board"),
    text(0, 960, 1920, 40, "{bbs.users} members · {bbs.online} online now · {bbs.visits_today} calls today",
         size=28, color="#c0d8ff", align="Center"),
], "First screen of every session (screen-format.md §1). Its form goes to the built-in login handler.",
    menus=False)

screen("newuser", "Join", [
    sky(),
    *banner("Join the board"),
    *window(460, 180, 1000, 780, "New user"),
    text(500, 255, 920, 80,
         "Pick a handle: 2 to 24 letters, digits, spaces, _ - or ., starting with a letter. "
         "Only your handle is required.", size=26, wrap=True),
    text(500, 345, 440, 36, "Handle", size=28),
    field("handle", 500, 385, 440, "Text(max: 24)", "Handle", required=True),
    text(980, 345, 440, 36, "Real name (optional)", size=28),
    field("real_name", 980, 385, 440, "Text(max: 60)", "Only if you want"),
    text(500, 465, 440, 36, "Password", size=28),
    field("password", 500, 505, 440, "Password", "At least 10 characters", required=True),
    text(980, 465, 440, 36, "Password again", size=28),
    field("password2", 980, 505, 440, "Password", "The same again", required=True),
    text(500, 585, 920, 36, "Invitation code (only if this board asks for one)", size=28),
    field("invite", 500, 625, 440, "Text(max: 40)", "Code"),
    field("agree", 500, 705, 580, "Check", "I have read and agree to the house rules", required=True, h=44),
    button(1100, 700, 320, 52, "Read the &rules", ['Document(name: "rules", title: "House rules")']),
    error_line(500, 770, 920),
    button(500, 860, 440, 64, "&Join", ['Submit(to: "new_member")']),
    button(980, 860, 440, 64, "&Back to log in", ['Goto("sign_in")']),
], "Joining (accounts.md §1). The handler applies the board's join mode (D-17).", menus=False)

screen("totp", "Two-step login", [
    sky(),
    *banner("Two-step login"),
    *window(610, 300, 700, 420, "Your code"),
    text(650, 380, 620, 80, "Open the authenticator app on your phone and type the six-digit code it shows "
         "for {bbs.name}.", size=26, wrap=True),
    field("code", 810, 480, 300, "Text(max: 6)", "123456", required=True, h=64),
    error_line(650, 560, 620),
    button(650, 620, 290, 60, "&Check", ['Submit(to: "totp")']),
    button(980, 620, 290, 60, "&Cancel", ['Goto("sign_in")']),
], "Two-step login (accounts.md §2, D-18). The handler is the built-in totp.", menus=False)

screen("totp_setup", "Set up two-step login", [
    sky(),
    *banner("Two-step login"),
    *window(360, 170, 1200, 800, "Set up two-step login"),
    text(400, 250, 1120, 80, "This board asks you to use two-step login. Scan the code below with an "
         "authenticator app, then type the six-digit code the app shows.", size=26, wrap=True),
    rect(760, 350, 400, 400, solid("white"), pen="black"),
    "// The QR code for this caller (ISSUES.md #16). Until that is settled, the secret is shown as text.",
    'Generated(plugin: "totp_qr", args: "")',
    text(760, 520, 400, 60, "QR code", size=36, color="gray", align="Center"),
    text(400, 770, 1120, 40, "Or type this key into the app: {totp.secret}", face="mono", size=26,
         align="Center"),
    field("code", 810, 830, 300, "Text(max: 6)", "123456", required=True, h=60),
    error_line(1130, 840, 400),
    button(560, 900, 380, 56, "&Turn it on", ['Submit(to: "totp_setup")']),
    button(980, 900, 380, 56, "&Log out", ["SignOut"]),
], "Shown after the password when the board requires two-step login and the caller has not set it up.",
    menus=False)

screen("change_password", "New password", [
    sky(),
    *banner("New password"),
    *window(610, 260, 700, 560, "Choose a new password"),
    text(650, 340, 620, 80, "The sysop gave you a temporary password. Choose your own before you go on.",
         size=26, wrap=True),
    text(650, 430, 620, 36, "New password", size=28),
    field("password", 650, 470, 620, "Password", "At least 10 characters", required=True),
    text(650, 540, 620, 36, "New password again", size=28),
    field("password2", 650, 580, 620, "Password", "The same again", required=True),
    error_line(650, 650, 620),
    button(650, 720, 290, 60, "&Save", ['Submit(to: "change_password")']),
    button(980, 720, 290, 60, "&Log out", ["SignOut"]),
], "Login step after a sysop set a temporary password (protocol.md §5).", menus=False)

# ------------------------------------------------------------------ the board

screen("welcome", "Welcome", [
    sky(),
    *banner("Welcome"),
    text(0, 220, 1920, 160, "Welcome back, {user.username}!", face="script", size=120, color="gold",
         align="Center", shadow=(4, "black")),
    'If(when: "session.new_member", then: [ '
    + text(0, 400, 1920, 50, "This is your first call. Make yourself at home.", size=34, color="white",
           align="Center")
    + " ], else: [ "
    + text(0, 400, 1920, 50, "Call number {user.visits} · last time {user.last_visit_at:relative}", size=34,
           color="white", align="Center")
    + " ])",
    'If(when: "session.new_mail", then: [ '
    + button(760, 520, 400, 90, "You have &mail!", ['Goto("mail")'], tip="{user.new.mail} new letters")
    + " ])",
    'If(when: "session.expired", then: [ '
    + text(0, 640, 1920, 50, "Your membership has run out: ask the sysop to renew it.",
           size=30, color="#ffb0b0", align="Center")
    + " ])",
    button(760, 760, 400, 90, "&Continue", ['Goto("main")'], tip="On to the main menu"),
    text(0, 880, 1920, 40, "Going on by itself in 20 seconds", size=24, color="#c0d8ff", align="Center"),
    *footer(),
], "The first screen after login. Goes on to the main menu by itself.",
    timers=['Timer(after: 20, actions: [Goto("main")])'])

main_tiles = []
grid = [
    ("✉", "Forums", ['Goto("forums")'], "Talk with the other members", "F"),
    ("🖫", "Files", ['Goto("files")'], "Download and upload files", "I"),
    ("✍", "Mail", ['Goto("mail")'], "Private mail, end-to-end encrypted", "M"),
    ("☎", "Chat", ['Goto("chat")'], "Chat rooms and paging", "C"),
    ("☺", "Who is on", ['Goto("whos_online")'], "Who else is here right now", "W"),
    ("✎", "House rules", ['Document(name: "rules", title: "House rules")'], "Read the rules", "R"),
    ("⚑", "Bulletins", ['Document(name: "bulletins", title: "Bulletins")'], "News from the sysop", "B"),
    ("☾", "Log off", ['Goto("sign_out")'], "Leave the board", "L"),
]
for i, (icon, cap, acts, tip, key) in enumerate(grid):
    col, row = i % 4, i // 4
    main_tiles += tile(120 + col * 440, 200 + row * 360, icon, cap, acts, tip, key)

screen("main", "Main menu", [
    sky(),
    *banner("Main menu"),
    *main_tiles,
    'If(when: "flag.sysop", then: [ '
    + button(1640, 930, 260, 56, "&Sysop", ['Document(name: "sysop", title: "Sysop notes")'], style="Flat",
             tip="Notes for the sysop: the sysop windows are in the terminal's Sysop menu")
    + " ])",
    *footer(),
], "The main menu: eight tiles. Each tile is a picture with an invisible hotspot over it.")


def area(name, title, subtitle, intro, buttons, comment):
    items = [sky(), *banner(subtitle), *window(360, 190, 1200, 760, title),
             text(400, 270, 1120, 120, intro, size=30, wrap=True)]
    y = 420
    for cap, acts, tip in buttons:
        items.append(button(560, y, 800, 76, cap, acts, tip=tip))
        y += 100
    items += footer()
    screen(name, title, items, comment)


area("forums", "Forums", "Forums",
     "{user.new.messages} new messages since your last call. Forums are open to every member; "
     "be kind, stay on topic.",
     [("&General discussion", ['OpenForums(forum: "main", title: "General")'], "The main conference"),
      ("&Search the forums", ["Search"], "Find a message"),
      ("&Main menu", ['Goto("main")'], None)],
     "Forums (content.md §3). The forum windows open beside the screen.")

area("files", "File libraries", "Files",
     "{bbs.files} files in the libraries. You can download {user.left.download_files} more files today.",
     [("&Browse the libraries", ['OpenLibraries(forum: "main", title: "Main libraries")'], None),
      ("&Upload a file", ['Upload("uploads")'], "Files are checked by the sysop before others see them"),
      ("&Search for a file", ["Search"], None),
      ("&Transfers", ["Transfers"], "Your download and upload queue"),
      ("&Main menu", ['Goto("main")'], None)],
     "File libraries (content.md §4).")

area("mail", "Mail", "Mail",
     "You have {user.new.mail} new letters. Private mail is end-to-end encrypted: only you and the "
     "people you write to can read it, not even the sysop.",
     [("&Open my mail", ["Mail"], None),
      ("Write to the &sysop", ["Mail"], "Letters to the sysop arrive in the sysop's own mailbox"),
      ("&Main menu", ['Goto("main")'], None)],
     "Mail (content.md §2, e2e.md).")

area("chat", "Chat", "Chat",
     "{bbs.online} callers online. Rooms are open to everyone; private chats are end-to-end encrypted.",
     [("The &lobby", ['Chat("lobby")'], "The main chat room"),
      ("The &games room", ['Chat("games")'], None),
      ("&Page someone", ["ChatWithMember"], "Invite another caller to a private chat"),
      ("Page the s&ysop", ["Page"], "{bbs.admin} answers when available"),
      ("&Main menu", ['Goto("main")'], None)],
     "Chat rooms and paging (content.md §5).")

area("whoison", "Who is on", "Who is on",
     "{bbs.online} callers are on {bbs.name} right now. The list shows each caller's handle, where they are "
     "and how long they have been on.",
     [("&Show the list", ["WhosOnline"], None),
      ("&Page someone", ["ChatWithMember"], None),
      ("&Main menu", ['Goto("main")'], None)],
     "Who is on (content.md §6).")

screen("logoff", "Log off", [
    sky(),
    *banner("Log off"),
    text(0, 260, 1920, 160, "Thanks for visiting, {user.username}!", face="script", size=110, color="gold",
         align="Center", shadow=(4, "black")),
    text(0, 450, 1920, 50, "You were on for {session.minutes_on} minutes. Come back soon.", size=34,
         color="white", align="Center"),
    button(560, 600, 380, 90, "&Log off now", ["SignOut"]),
    button(980, 600, 380, 90, "&Stay a while", ["Back"]),
    *footer(),
], "Saying goodbye. SignOut asks once more before it ends the session.", transition="ToBlack")

screen("out_of_time", "Out of time", [
    sky(),
    *banner("Out of time"),
    *window(560, 300, 800, 420, "Time is up"),
    text(600, 380, 720, 160, "You have used all your time for now. Your time comes back at the start of "
         "the next period; the sysop can tell you more.", size=30, wrap=True),
    button(600, 600, 340, 70, "Sign &out", ["SignOut"]),
    button(980, 600, 340, 70, "&Page the sysop", ["Page"]),
], "Shown when session.out_of_time becomes true. Logs off by itself after a minute.",
    timers=["Timer(after: 60, actions: [SignOut])"], menus=False)

screen("missing", "Screen missing", [
    sky(),
    *banner("Screen missing"),
    *window(560, 300, 800, 420, "Nothing here yet"),
    text(600, 380, 720, 160, "The screen you asked for is not on this board yet. The sysop has been told.",
         size=30, wrap=True),
    button(600, 600, 340, 70, "&Back", ["Back"]),
    button(980, 600, 340, 70, "&Main menu", ['Goto("main")']),
], "Shown in place of a screen that does not exist; the server logs the name.", menus=False)

screen("error", "Error", [
    sky(),
    *banner("Something went wrong"),
    *window(560, 300, 800, 420, "Sorry"),
    text(600, 380, 720, 160, "Something went wrong on the board. It has been logged for the sysop. "
         "Please try again.", size=30, wrap=True),
    button(600, 600, 340, 70, "&Back", ["Back"]),
    button(980, 600, 340, 70, "&Main menu", ['Goto("main")']),
], "Shown when a screen cannot be drawn or a handler fails.", menus=False)

print("written to", OUT)
