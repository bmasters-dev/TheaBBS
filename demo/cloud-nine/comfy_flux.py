#!/usr/bin/env python3
"""Make Cloud Nine's pictures with Flux 3 Klein through a local ComfyUI.

    python3 -I demo/cloud-nine/comfy_flux.py [--only NAME,...] [--take N] [--again]

Reads the prompts in PROMPTS.md, queues one picture per prompt on ComfyUI
(http://127.0.0.1:8188, or $COMFY), and saves each into raw/ under its file name.
A picture that is already in raw/ is skipped unless --again is given. --take N keeps
N tries of each as NAME.tryK.png for choosing by hand. Seeds are fixed per file name,
so a run makes the same pictures again.
"""

import hashlib
import json
import os
import re
import sys
import time
import urllib.parse
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
RAW = os.path.join(HERE, "raw")
COMFY = os.environ.get("COMFY", "http://127.0.0.1:8188")

STYLE = ("Frutiger Aero style, glossy, clean, bright saturated sky blue and fresh green, "
         "soft studio lighting, high detail, 2007 desktop aesthetic")
PHOTO = "sharp natural photograph, daylight"
ICON = "A glossy 3D icon of {}, centered on a plain white background, no text. " + STYLE
AVATAR = ("A glossy 3D cartoon avatar portrait of {}, head and shoulders, soft sky blue "
          "gradient background, friendly expression, no text. " + STYLE)
COVER = ('An album cover for the band "{}" called "{}": {}, with the band name and album '
         "title in clean modern lettering. " + STYLE)


def jobs():
    """(file, width, height, prompt) for every picture in PROMPTS.md."""
    text = open(os.path.join(HERE, "PROMPTS.md"), encoding="utf-8").read()
    out = []
    section = ""
    for line in text.splitlines():
        if line.startswith("## "):
            section = line[3:]
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")] if line.startswith("|") else []
        if section.startswith("1.") and cells and cells[0].startswith("`"):
            out.append((cells[0].strip("`"), 1920, 1088, cells[1].replace("+ style", STYLE)))
        elif section.startswith("2.") and cells and cells[0].startswith("`"):
            w, h = (int(x) for x in cells[1].split("×"))
            out.append((cells[0].strip("`"), w, h, cells[2]))
        elif section.startswith("3.") and cells and cells[0].startswith("`"):
            out.append((cells[0].strip("`"), 1024, 1024, ICON.format(cells[1])))
        elif section.startswith("4.") and cells and cells[0].startswith("`"):
            out.append((cells[0].strip("`"), 1024, 1024, cells[1].replace("+ style", STYLE)))
        elif section.startswith("5.") and (m := re.match(r"(\d+)\. (.+)", line)):
            out.append((f"avatar-{int(m[1]):02}.png", 1024, 1024, AVATAR.format(m[2])))
        elif section.startswith("6.") and (m := re.match(r"(\d+)\. (.+)", line)):
            scene = m[2]
            if "(*photo*)" in scene:
                prompt = scene.replace(" (*photo*)", "") + ", " + PHOTO
            else:
                prompt = scene + ". " + STYLE
            out.append((f"pic-{int(m[1]):02}.png", 1920, 1088, prompt))
        elif section.startswith("7.") and cells and cells[0].isdigit():
            out.append((f"cover-{cells[0]}.png", 1024, 1024, COVER.format(cells[1], cells[2], cells[3])))
    return out


def graph(prompt, width, height, seed, prefix):
    """The Flux 3 Klein text-to-picture graph, as the saved workflow has it."""
    return {
        "1": {"class_type": "UNETLoader", "inputs": {"unet_name": "flux3-image-klein-bf16.safetensors", "weight_dtype": "default"}},
        "2": {"class_type": "CLIPLoader", "inputs": {"clip_name": "qwen3vl_4b_bf16.safetensors", "type": "flux3", "device": "default"}},
        "3": {"class_type": "VAELoader", "inputs": {"vae_name": "flux2-vae.safetensors"}},
        "4": {"class_type": "CLIPTextEncode", "inputs": {"clip": ["2", 0], "text": prompt}},
        "5": {"class_type": "CLIPTextEncode", "inputs": {"clip": ["2", 0], "text": ""}},
        "6": {"class_type": "EmptyFlux2LatentImage", "inputs": {"width": width, "height": height, "batch_size": 1}},
        "7": {"class_type": "ModelSamplingFlux", "inputs": {"model": ["1", 0], "max_shift": 2.77259, "base_shift": 2.77259, "width": width, "height": height}},
        "8": {"class_type": "KSampler", "inputs": {"model": ["7", 0], "positive": ["4", 0], "negative": ["5", 0], "latent_image": ["6", 0], "seed": seed, "steps": 16, "cfg": 1.0, "sampler_name": "euler", "scheduler": "simple", "denoise": 1.0}},
        "9": {"class_type": "VAEDecode", "inputs": {"samples": ["8", 0], "vae": ["3", 0]}},
        "10": {"class_type": "SaveImage", "inputs": {"images": ["9", 0], "filename_prefix": prefix}},
    }


def call(path, body=None):
    req = urllib.request.Request(COMFY + path, data=None if body is None else json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()


def main():
    args = sys.argv[1:]
    only = set(args[args.index("--only") + 1].split(",")) if "--only" in args else None
    take = int(args[args.index("--take") + 1]) if "--take" in args else 1
    again = "--again" in args
    os.makedirs(RAW, exist_ok=True)
    queued = {}
    for name, w, h, prompt in jobs():
        if only and name not in only and name.removesuffix(".png") not in only:
            continue
        for k in range(take):
            out = name if take == 1 else name.replace(".png", f".try{k + 1}.png")
            if os.path.exists(os.path.join(RAW, out)) and not again:
                continue
            seed = int(hashlib.sha256(f"{out}".encode()).hexdigest()[:12], 16)
            if again:
                seed += int(time.time())
            reply = json.loads(call("/prompt", {"prompt": graph(prompt, w, h, seed, "cloudnine/" + out[:-4])}))
            queued[reply["prompt_id"]] = out
    print(f"queued {len(queued)}", flush=True)
    while queued:
        time.sleep(2)
        for pid, out in list(queued.items()):
            hist = json.loads(call(f"/history/{pid}")).get(pid)
            if not hist:
                continue
            if hist.get("status", {}).get("status_str") == "error":
                print(f"FAILED {out}", flush=True)
                del queued[pid]
                continue
            for node in hist.get("outputs", {}).values():
                for img in node.get("images", []):
                    q = urllib.parse.urlencode({"filename": img["filename"], "subfolder": img["subfolder"], "type": img["type"]})
                    with open(os.path.join(RAW, out), "wb") as f:
                        f.write(call("/view?" + q))
            print(f"saved {out} ({len(queued) - 1} to go)", flush=True)
            del queued[pid]


if __name__ == "__main__":
    main()
