#!/usr/bin/env python3
"""A finished film as something to read: what is seen, beside what is said.

    python3 scripts/lesson-watch.py mail [--every=2]

Writes out/lessons/watch/<id>-N.jpg: a frame every two seconds of the film
itself (not of the project it was made from), each with its time and the
caption on screen then. For somebody checking a film who has not seen it.
"""
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
every = next((float(a.split("=")[1]) for a in sys.argv[1:] if a.startswith("--every=")), 2.0)
FONT = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 19)
W, H, PER_ROW, PER_PAGE = 880, 495, 3, 9

for id in [a for a in sys.argv[1:] if not a.startswith("--")]:
    out = ROOT / "out/lessons/watch"
    out.mkdir(parents=True, exist_ok=True)
    for old in out.glob(f"{id}-*.jpg"):
        old.unlink()
    film = ROOT / f"out/lessons/{id}.mp4"
    cues = json.loads((ROOT / f"out/lessons/{id}.made.json").read_text())["cues"]
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(
            ["ffmpeg", "-v", "error", "-i", film, "-vf", f"select='not(mod(n,{round(every * 30)}))',scale={W}:{H}", "-fps_mode", "passthrough", "-q:v", "3", f"{tmp}/%04d.jpg"],
            check=True,
        )
        frames = sorted(Path(tmp).glob("*.jpg"))
        for n in range(0, len(frames), PER_PAGE):
            page = frames[n : n + PER_PAGE]
            rows = -(-len(page) // PER_ROW)
            sheet = Image.new("RGB", (PER_ROW * (W + 8) + 8, rows * (H + 60) + 8), "#202028")
            draw = ImageDraw.Draw(sheet)
            for i, f in enumerate(page):
                x, y = 8 + (i % PER_ROW) * (W + 8), 8 + (i // PER_ROW) * (H + 60)
                at = (n + i) * every
                said = next((c["text"] for c in cues if c["from"] <= at <= c["to"]), "")
                sheet.paste(Image.open(f), (x, y))
                draw.text((x, y + H + 6), f"{int(at // 60)}:{at % 60:04.1f}  {said}", font=FONT, fill="#fff")
            sheet.save(out / f"{id}-{n // PER_PAGE + 1}.jpg", quality=86)
        print(f"{id}: {len(frames)} frames, {-(-len(frames) // PER_PAGE)} sheets")
