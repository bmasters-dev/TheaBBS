#!/usr/bin/env python3
"""Make Cloud Nine's six videos with Wan 2.2 (picture to video) through a local ComfyUI.

    python3 -I demo/cloud-nine/comfy_wan.py [--only 1,4] [--again]

Each video starts from one of the Flux pictures in raw/ (run comfy_flux.py first) and
is saved as raw/video-N.mp4: 1280x720, five seconds at 32 frames a second (Wan's 16,
doubled with RIFE). The media step loops them gently to a useful length.
"""

import json
import os
import sys
import time
import urllib.parse
import urllib.request
import uuid

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
RAW = os.path.join(HERE, "raw")
COMFY = os.environ.get("COMFY", "http://127.0.0.1:8188")

# (start picture in raw/, what moves)
VIDEOS = [
    ("bg-sky.png", "Big fluffy white clouds drift slowly across a bright blue sky, the sun glow "
     "shimmers gently, slow steady camera, peaceful."),
    ("pic-04.png", "Glossy soap bubbles float and rise slowly over the green meadow, swaying in a "
     "light breeze, grass moving softly, rainbow sheen on the bubbles."),
    ("pic-03.png", "The dolphin leaps out of the turquoise sea and dives back in with a splash, "
     "water droplets sparkling in the sunset light, gentle waves."),
    ("pic-08.png", "The hot air balloon drifts slowly upward through the cotton clouds, clouds "
     "rolling past, slow gentle camera following the balloon."),
    ("pic-09.png", "The waterfall pours and splashes into the pool, mist rising, leaves of the "
     "rainforest trembling in the breeze, sunlight flickering."),
    ("pic-13.png", "Orange and white koi fish swim slowly between the lily pads, ripples "
     "spreading across the clear pond surface, seen from above."),
]

NEG = ("色调艳丽，过曝，静态，细节模糊不清，字幕，风格，作品，画作，画面，静止，整体发灰，最差质量，低质量，"
       "JPEG压缩残留，丑陋的，残缺的，多余的手指，画得不好的手部，画得不好的脸部，畸形的，毁容的，形态畸形的肢体，"
       "手指融合，静止不动的画面，杂乱的背景，三条腿，背景人很多，倒着走, "
       "fast motion, jerky movement, camera shake, rapid zoom, cuts, text, watermark, morphing")


def graph(n, image, prompt):
    seed = 7700 + n
    return {
        "1": {"class_type": "UNETLoader", "inputs": {"unet_name": "wan2.2_i2v_high_noise_14B_fp8_scaled.safetensors", "weight_dtype": "default"}},
        "2": {"class_type": "UNETLoader", "inputs": {"unet_name": "wan2.2_i2v_low_noise_14B_fp8_scaled.safetensors", "weight_dtype": "default"}},
        "3": {"class_type": "ModelSamplingSD3", "inputs": {"model": ["1", 0], "shift": 5.0}},
        "4": {"class_type": "ModelSamplingSD3", "inputs": {"model": ["2", 0], "shift": 5.0}},
        "5": {"class_type": "CLIPLoader", "inputs": {"clip_name": "umt5_xxl_fp8_e4m3fn_scaled.safetensors", "type": "wan", "device": "default"}},
        "6": {"class_type": "VAELoader", "inputs": {"vae_name": "wan_2.1_vae.safetensors"}},
        "7": {"class_type": "CLIPTextEncode", "inputs": {"clip": ["5", 0], "text": prompt}},
        "8": {"class_type": "CLIPTextEncode", "inputs": {"clip": ["5", 0], "text": NEG}},
        "9": {"class_type": "LoadImage", "inputs": {"image": image}},
        "10": {"class_type": "WanFirstLastFrameToVideo", "inputs": {"positive": ["7", 0], "negative": ["8", 0], "vae": ["6", 0], "start_image": ["9", 0], "width": 1280, "height": 720, "length": 81, "batch_size": 1}},
        "11": {"class_type": "KSamplerAdvanced", "inputs": {"model": ["3", 0], "positive": ["10", 0], "negative": ["10", 1], "latent_image": ["10", 2], "add_noise": "enable", "noise_seed": seed, "steps": 20, "cfg": 4.0, "sampler_name": "euler", "scheduler": "simple", "start_at_step": 0, "end_at_step": 7, "return_with_leftover_noise": "enable"}},
        "12": {"class_type": "KSamplerAdvanced", "inputs": {"model": ["4", 0], "positive": ["10", 0], "negative": ["10", 1], "latent_image": ["11", 0], "add_noise": "disable", "noise_seed": 0, "steps": 20, "cfg": 3.5, "sampler_name": "euler", "scheduler": "simple", "start_at_step": 7, "end_at_step": 10000, "return_with_leftover_noise": "disable"}},
        "13": {"class_type": "VAEDecode", "inputs": {"samples": ["12", 0], "vae": ["6", 0]}},
        "14": {"class_type": "RIFE VFI", "inputs": {"frames": ["13", 0], "ckpt_name": "rife49.pth", "clear_cache_after_n_frames": 10, "multiplier": 2, "fast_mode": True, "ensemble": True, "scale_factor": 1.0, "dtype": "float32", "torch_compile": False, "batch_size": 1}},
        "15": {"class_type": "CreateVideo", "inputs": {"images": ["14", 0], "fps": 32.0}},
        "16": {"class_type": "SaveVideo", "inputs": {"video": ["15", 0], "filename_prefix": f"cloudnine/video-{n}", "format": "mp4", "codec": "auto"}},
    }


def call(path, body=None, raw=None, ctype="application/json"):
    data = raw if raw is not None else (None if body is None else json.dumps(body).encode())
    req = urllib.request.Request(COMFY + path, data=data, headers={"Content-Type": ctype})
    with urllib.request.urlopen(req, timeout=120) as r:
        return r.read()


def upload(path, name):
    """Send a 1280x720 copy of a picture to ComfyUI's input folder."""
    im = Image.open(path).convert("RGB")
    scale = max(1280 / im.width, 720 / im.height)
    im = im.resize((round(im.width * scale), round(im.height * scale)), Image.LANCZOS)
    left, top = (im.width - 1280) // 2, (im.height - 720) // 2
    tmp = os.path.join(RAW, ".upload.png")
    im.crop((left, top, left + 1280, top + 720)).save(tmp)
    boundary = uuid.uuid4().hex
    body = (f"--{boundary}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{name}\"\r\n"
            "Content-Type: image/png\r\n\r\n").encode() + open(tmp, "rb").read() + \
        (f"\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"overwrite\"\r\n\r\ntrue\r\n"
         f"--{boundary}--\r\n").encode()
    os.remove(tmp)
    return json.loads(call("/upload/image", raw=body, ctype=f"multipart/form-data; boundary={boundary}"))["name"]


def main():
    args = sys.argv[1:]
    only = {int(x) for x in args[args.index("--only") + 1].split(",")} if "--only" in args else None
    again = "--again" in args
    queued = {}
    for n, (pic, prompt) in enumerate(VIDEOS, 1):
        out = f"video-{n}.mp4"
        if (only and n not in only) or (os.path.exists(os.path.join(RAW, out)) and not again):
            continue
        name = upload(os.path.join(RAW, pic), f"cloudnine-start-{n}.png")
        queued[json.loads(call("/prompt", {"prompt": graph(n, name, prompt)}))["prompt_id"]] = out
    print(f"queued {len(queued)}", flush=True)
    while queued:
        time.sleep(5)
        for pid, out in list(queued.items()):
            hist = json.loads(call(f"/history/{pid}")).get(pid)
            if not hist:
                continue
            if hist.get("status", {}).get("status_str") == "error":
                print(f"FAILED {out}: {json.dumps(hist['status'])[:400]}", flush=True)
            for node in hist.get("outputs", {}).values():
                for key in ("images", "videos", "gifs"):
                    for v in node.get(key, []):
                        if not v["filename"].endswith(".mp4"):
                            continue
                        q = urllib.parse.urlencode({"filename": v["filename"], "subfolder": v["subfolder"], "type": v["type"]})
                        with open(os.path.join(RAW, out), "wb") as f:
                            f.write(call("/view?" + q))
                        print(f"saved {out}", flush=True)
            del queued[pid]


if __name__ == "__main__":
    main()
