#!/usr/bin/env python3
"""Draws Thea, the TheaBBS mascot (D-71), from her pixel map.

    python3 -I scripts/make-icons.py

Writes `assets/logo/theabbs.svg` (the master, any size) and the PNG icons in
`assets/icons/hicolor/<size>x<size>/apps/`: `theabbs.png` (the terminal, and
TheaBBS itself) and one for each other program, Thea on its own color with a
badge in the corner, so a panel tells them apart (D-112). The programs use them
as their window icons. Change them here, never in the files it writes.
Needs Pillow (Debian: python3-pil).
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent

# The left half of each row; the right half is its mirror image.
# G: gold (rays, necklace, robe), H: hair, C: face and neck, .: background.
HALF = [
    "G...G..G",
    ".G...G..",
    "........",
    ".....HHH",
    "....HHHH",
    "...HHCCC",
    "...HCCCC",
    "...HC.CC",
    "...HCCCC",
    "...HCCCC",
    "...HHCC.",
    "..HHHHCC",
    "..HHH.CC",
    ".HHHH.GG",
    ".HH.GGGG",
    "HH.GGGGG",
]
COLORS = {"G": "#E9B44C", "H": "#B9822B", "C": "#F7EFDC"}
NIGHT = "#1C1F3F"  # midnight indigo, behind her

# Each program's icon: (background, badge plate, badge). The badge is 5 by 5
# cells, "#" in the background's dark ink, on a plate in the bottom right.
APPS = {
    "theabbs": (NIGHT, None, None),
    "theabbs-conf": (  # the admin's: a gear
        "#14463F",
        "#7FD1C1",
        ["#.#.#", ".###.", "##.##", ".###.", "#.#.#"],
    ),
    "theabbs-build": (  # the screen builder: a pencil
        "#4A1F55",
        "#E7A6F0",
        ["...##", "..###", ".###.", "#.#..", "##..."],
    ),
    "theabbs-board": (  # the board: on while its window is open
        "#5C1E1E",
        "#F28B82",
        ["..#..", "#.#.#", "#...#", "#...#", ".###."],
    ),
    "theabbs-view": (  # the screen viewer: an eye
        "#3D3A12",
        "#E2D86A",
        [".....", ".###.", "#.#.#", ".###.", "....."],
    ),
}
INK = "#1C1F3F"

# Icon size -> (pixels per cell, margin). Whole pixels per cell keep her crisp.
SIZES = {16: (1, 0), 24: (1, 4), 32: (2, 0), 48: (2, 8), 64: (3, 8), 128: (7, 8), 256: (14, 16)}


def grid() -> list[str]:
    return [row + row[::-1] for row in HALF]


def png(size: int, app: str = "theabbs") -> Image.Image:
    cell, margin = SIZES[size]
    back, plate, badge = APPS[app]
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    if margin:
        draw.rounded_rectangle((0, 0, size - 1, size - 1), radius=round(size * 0.18), fill=back)
    else:
        draw.rectangle((0, 0, size - 1, size - 1), fill=back)

    def dot(x: int, y: int, color: str) -> None:
        x0, y0 = margin + x * cell, margin + y * cell
        draw.rectangle((x0, y0, x0 + cell - 1, y0 + cell - 1), fill=color)

    for y, row in enumerate(grid()):
        for x, c in enumerate(row):
            if c in COLORS:
                dot(x, y, COLORS[c])
    if badge:
        # A 7 by 7 plate in cells 9 to 15, its corners cut, the badge inside,
        # leaving Thea's face.
        for y in range(9, 16):
            for x in range(9, 16):
                if (x, y) not in ((9, 9), (15, 9), (9, 15), (15, 15)):
                    dot(x, y, plate)
        for y, row in enumerate(badge):
            for x, c in enumerate(row):
                if c == "#":
                    dot(10 + x, 10 + y, INK)
    return img


def svg() -> str:
    paths = {c: "" for c in COLORS}
    for y, row in enumerate(grid()):
        for x, c in enumerate(row):
            if c in COLORS:
                paths[c] += f"M{20 + x * 10} {20 + y * 10}h10v10h-10z"
    body = "".join(f'<path fill="{COLORS[c]}" d="{d}"/>' for c, d in paths.items())
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200" '
        'shape-rendering="crispEdges" role="img" aria-label="Thea, the TheaBBS mascot">'
        f'<rect width="200" height="200" rx="36" fill="{NIGHT}"/>{body}</svg>\n'
    )


def main() -> None:
    logo = ROOT / "assets" / "logo"
    logo.mkdir(parents=True, exist_ok=True)
    (logo / "theabbs.svg").write_text(svg())
    for size in SIZES:
        out = ROOT / "assets" / "icons" / "hicolor" / f"{size}x{size}" / "apps"
        out.mkdir(parents=True, exist_ok=True)
        for app in APPS:
            png(size, app).save(out / f"{app}.png", optimize=True)
    print(f"Thea drawn: assets/logo/theabbs.svg and {len(APPS)} icons in {len(SIZES)} PNG sizes.")


if __name__ == "__main__":
    main()
