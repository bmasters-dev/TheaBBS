#!/usr/bin/env python3
"""Draws the sample add-ons' pictures and sounds (M12): every one made
here from numbers, nothing borrowed or generated elsewhere. Standard
library only. Run it from anywhere; it writes into the samples' img/ and
sound/ folders, and the same input always gives the same files.

    python3 addons/make_art.py
"""

import math
import random
import struct
import wave
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent


def png(path, width, height, pixel):
    """Writes an RGBA PNG; pixel(x, y) gives (r, g, b, a)."""
    rows = bytearray()
    for y in range(height):
        rows.append(0)
        for x in range(width):
            rows.extend(max(0, min(255, int(c))) for c in pixel(x, y))

    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF))

    data = (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
            + chunk(b"IEND", b""))
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def wav(path, seconds, sample, rate=22050):
    """Writes a 16-bit mono WAV; sample(t) gives -1..1 at t seconds."""
    frames = bytearray()
    for i in range(int(seconds * rate)):
        v = max(-1.0, min(1.0, sample(i / rate)))
        frames.extend(struct.pack("<h", int(v * 32000)))
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(rate)
        f.writeframes(bytes(frames))


def tone(freq, t, fade):
    return math.sin(2 * math.pi * freq * t) * math.exp(-t / fade)


# ---- tricks: a card table ----

def felt():
    """A green baize tile: fine noise over a deep green, seamless."""
    rnd = random.Random(7)
    noise = [[rnd.random() for _ in range(64)] for _ in range(64)]

    def pixel(x, y):
        n = (noise[y][x] + noise[y][(x + 1) % 64] + noise[(y + 1) % 64][x]) / 3
        return (18 + 14 * n, 92 + 30 * n, 46 + 18 * n, 255)
    png(HERE / "tricks/img/felt.png", 64, 64, pixel)


def chip():
    """A gold chip with a white ring of notches, on transparency."""
    size, c = 96, 47.5

    def pixel(x, y):
        dx, dy = x - c, y - c
        r = math.hypot(dx, dy)
        if r > 46:
            return (0, 0, 0, 0)
        edge = max(0.0, min(1.0, 46 - r))
        a = math.atan2(dy, dx)
        if 34 < r <= 46 and int((a + math.pi) / (2 * math.pi) * 12) % 2 == 0:
            return (245, 245, 235, 255 * edge)
        if 30 < r <= 34:
            return (120, 80, 10, 255)
        shade = 1 - r / 90
        return (230 * shade + 20, 170 * shade + 20, 30, 255 * edge)
    png(HERE / "tricks/img/chip.png", size, size, pixel)


def card_sounds():
    rnd = random.Random(3)
    # A dealt card: a short burst of noise, falling away.
    wav(HERE / "tricks/sound/deal.wav", 0.12,
        lambda t: (rnd.random() * 2 - 1) * math.exp(-t / 0.025) * 0.8)
    # A card laid down: a soft knock.
    wav(HERE / "tricks/sound/play.wav", 0.18,
        lambda t: tone(180, t, 0.03) * 0.9 + (rnd.random() * 2 - 1) * math.exp(-t / 0.01) * 0.3)
    # The game won: three rising notes.
    notes = [(0.0, 523.25), (0.14, 659.25), (0.28, 783.99)]
    wav(HERE / "tricks/sound/win.wav", 0.9,
        lambda t: sum(tone(f, t - s, 0.25) * 0.4 for s, f in notes if t >= s))


# ---- daily_code: a padlock ----

def lock():
    """A padlock: a gray shackle over a brass body with a keyhole."""
    w, h = 96, 112

    def pixel(x, y):
        # The shackle: an arch of a ring.
        cx, cy = 47.5, 44
        r = math.hypot(x - cx, y - cy)
        if y < 48 and 24 <= r <= 34:
            return (170, 175, 185, 255)
        if 44 <= y < 58 and (14 <= x < 24 or 72 <= x < 82):
            return (170, 175, 185, 255)
        # The body, with rounded corners.
        if 52 <= y < 108 and 8 <= x < 88:
            corner = min(x - 8, 87 - x, y - 52, 107 - y)
            if corner < 6 and math.hypot(max(0, 6 - min(x - 8, 87 - x)), max(0, 6 - min(y - 52, 107 - y))) > 6:
                return (0, 0, 0, 0)
            # The keyhole.
            if math.hypot(x - 47.5, y - 74) < 7 or (46 <= x < 50 and 74 <= y < 92):
                return (40, 30, 10, 255)
            shade = 1 - (y - 52) / 140
            return (200 * shade + 30, 150 * shade + 20, 40, 255)
        return (0, 0, 0, 0)
    png(HERE / "daily_code/img/lock.png", w, h, pixel)


def code_sounds():
    # Solved: a bright chord that rings out.
    wav(HERE / "daily_code/sound/solve.wav", 1.0,
        lambda t: sum(tone(f, t, 0.35) for f in (523.25, 659.25, 783.99, 1046.5)) * 0.22)
    # Out of guesses: two low notes, falling.
    wav(HERE / "daily_code/sound/miss.wav", 0.7,
        lambda t: (tone(220, t, 0.15) if t < 0.25 else tone(165, t - 0.25, 0.2)) * 0.6)


if __name__ == "__main__":
    felt()
    chip()
    card_sounds()
    lock()
    code_sounds()
    print("make_art: tricks and daily_code pictures and sounds drawn")
