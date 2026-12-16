#!/usr/bin/env python3
"""Make Cloud Nine's eight songs with ACE-Step 1.5 through a local ComfyUI.

    python3 -I demo/cloud-nine/comfy_ace.py [--only 1,4] [--again]

Saves raw/song-N.mp3 (song N belongs to band and cover N in PROMPTS.md). The bands
are made up and so are the words; seeds are fixed, so a run makes the same songs.
"""

import json
import os
import sys
import time
import urllib.parse
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
RAW = os.path.join(HERE, "raw")
COMFY = os.environ.get("COMFY", "http://127.0.0.1:8188")

# (band, title, tags, bpm, key, seconds, words)
SONGS = [
    ("Aqua Lagoon", "Glass Horizon",
     "dreamy chillwave, glossy synth pads, shimmering electric piano, soft four-on-the-floor beat, "
     "warm bass, airy female vocals, 2007 summer pop, bright and hopeful", 104, "A major", 80,
     "[verse]\nBlue glass over the water line,\nevery wave a window shine.\n\n[chorus]\n"
     "Glass horizon, carry me home,\nthrough the bubbles, through the foam.\n\n[outro]\nGlass horizon"),
    ("The Cumulus Club", "Sky High",
     "upbeat indie pop, handclaps, jangly guitars, glockenspiel, group vocals, sunny, carefree, "
     "whistling hook", 122, "D major", 75,
     "[verse]\nWoke up early, painted the sky,\nfour little clouds just drifting by.\n\n[chorus]\n"
     "Sky high, sky high, we don't need a reason why,\nsky high, sky high, wave the rain goodbye."),
    ("Bubbleworks", "Fizz",
     "bubbly chiptune pop, square wave lead, bouncy bass, crisp drum machine, playful, fast, "
     "8-bit arpeggios", 140, "C major", 70, "[instrumental]"),
    ("Neon Meadow", "Daydream Static",
     "lo-fi hip hop, dusty vinyl crackle, mellow Rhodes chords, lazy boom bap drums, soft synth "
     "swells, nostalgic, relaxed evening", 84, "F major", 85, "[instrumental]"),
    ("Polar Pixel", "Snow Mode",
     "cozy electronic, twinkling bells, soft plucked synths, gentle breakbeat, wintery, sparkling, "
     "calm and happy", 96, "E major", 75, "[instrumental]"),
    ("Dial-Up Dreams", "56K",
     "retro synthwave, analog arpeggiator, gated reverb drums, bright lead synth, driving bass, "
     "nostalgic computer night", 110, "A minor", 80,
     "[verse]\nScreen is glowing, line is free,\nhandshake singing just for me.\n\n[chorus]\n"
     "Fifty-six K, take me away,\nevery byte a brighter day."),
    ("Lakeside Radio", "Ripples",
     "acoustic folk pop, fingerpicked guitar, soft brushes, ukulele, warm male vocals, gentle "
     "harmonies, sunny lake afternoon", 92, "G major", 85,
     "[verse]\nStone goes skipping, one two three,\nrings go running out to sea.\n\n[chorus]\n"
     "Ripples on the water, ripples in the sun,\nevery little circle says the day is young."),
    ("Silver Lining", "After the Rain",
     "uplifting pop rock, piano intro, soaring guitars, big drums, bright female vocals, "
     "anthemic, optimistic", 118, "Bb major", 85,
     "[verse]\nGray was the morning, heavy and slow,\nthen came a light from the hill below.\n\n"
     "[chorus]\nAfter the rain, the sky comes clean,\nthe greenest green I've ever seen."),
]


def graph(n, song):
    band, title, tags, bpm, key, seconds, words = song
    seed = 9000 + n
    return {
        "1": {"class_type": "UNETLoader", "inputs": {"unet_name": "acestep_v1.5_xl_turbo_bf16.safetensors", "weight_dtype": "default"}},
        "2": {"class_type": "ModelSamplingAuraFlow", "inputs": {"model": ["1", 0], "shift": 3.0}},
        "3": {"class_type": "DualCLIPLoader", "inputs": {"clip_name1": "qwen_0.6b_ace15.safetensors", "clip_name2": "qwen_4b_ace15.safetensors", "type": "ace", "device": "default"}},
        "4": {"class_type": "VAELoader", "inputs": {"vae_name": "ace_1.5_vae.safetensors"}},
        "5": {"class_type": "TextEncodeAceStepAudio1.5", "inputs": {
            "clip": ["3", 0], "tags": tags, "lyrics": words, "seed": seed, "bpm": bpm,
            "duration": float(seconds), "timesignature": "4", "language": "en", "keyscale": key,
            "generate_audio_codes": True, "cfg_scale": 2.0, "temperature": 0.85, "top_p": 0.9,
            "top_k": 0, "min_p": 0.0}},
        "6": {"class_type": "ConditioningZeroOut", "inputs": {"conditioning": ["5", 0]}},
        "7": {"class_type": "EmptyAceStep1.5LatentAudio", "inputs": {"seconds": float(seconds), "batch_size": 1}},
        "8": {"class_type": "KSampler", "inputs": {"model": ["2", 0], "positive": ["5", 0], "negative": ["6", 0], "latent_image": ["7", 0], "seed": seed, "steps": 8, "cfg": 1.0, "sampler_name": "euler", "scheduler": "simple", "denoise": 1.0}},
        "9": {"class_type": "VAEDecodeAudio", "inputs": {"samples": ["8", 0], "vae": ["4", 0]}},
        "10": {"class_type": "SaveAudioMP3", "inputs": {"audio": ["9", 0], "filename_prefix": f"cloudnine/song-{n}", "quality": "V0"}},
    }


def call(path, body=None):
    req = urllib.request.Request(COMFY + path, data=None if body is None else json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()


def main():
    args = sys.argv[1:]
    only = {int(x) for x in args[args.index("--only") + 1].split(",")} if "--only" in args else None
    again = "--again" in args
    os.makedirs(RAW, exist_ok=True)
    queued = {}
    for n, song in enumerate(SONGS, 1):
        out = f"song-{n}.mp3"
        if (only and n not in only) or (os.path.exists(os.path.join(RAW, out)) and not again):
            continue
        queued[json.loads(call("/prompt", {"prompt": graph(n, song)}))["prompt_id"]] = out
    print(f"queued {len(queued)}", flush=True)
    while queued:
        time.sleep(3)
        for pid, out in list(queued.items()):
            hist = json.loads(call(f"/history/{pid}")).get(pid)
            if not hist:
                continue
            if hist.get("status", {}).get("status_str") == "error":
                print(f"FAILED {out}: {json.dumps(hist['status'])[:400]}", flush=True)
            for node in hist.get("outputs", {}).values():
                for a in node.get("audio", []):
                    q = urllib.parse.urlencode({"filename": a["filename"], "subfolder": a["subfolder"], "type": a["type"]})
                    with open(os.path.join(RAW, out), "wb") as f:
                        f.write(call("/view?" + q))
                    print(f"saved {out}", flush=True)
            del queued[pid]


if __name__ == "__main__":
    main()
