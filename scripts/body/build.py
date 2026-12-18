#!/usr/bin/env python3
"""Build the 3D body assets for Health from MakeHuman's CC0 data.

The base mesh and shape targets are MakeHuman assets released under CC0 1.0
(see LICENSE.md section C in the MakeHuman repository). MakeHuman's own
program is AGPL; its macro modifier blending was read only to understand the
arithmetic, and the arithmetic here is written afresh.

Pinned MakeHuman revision:
  a8bc2d54ff0ac92e78ff71431b1023eda42bf482
  https://github.com/makehumancommunity/makehuman/tree/a8bc2d54ff0ac92e78ff71431b1023eda42bf482
Raw files:
  https://raw.githubusercontent.com/makehumancommunity/makehuman/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/data/3dobjs/base.obj
  https://raw.githubusercontent.com/makehumancommunity/makehuman/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/data/targets/macrodetails/...
  https://raw.githubusercontent.com/makehumancommunity/makehuman/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/data/rigs/default.mhskel
  https://raw.githubusercontent.com/makehumancommunity/makehuman/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/data/rigs/default_weights.mhw

Run with:
  python3 -I scripts/body/build.py --cache ~/.cache/jatayu-body
"""

import argparse
import json
import math
import os
import struct
import sys
import urllib.request
import zlib
from pathlib import Path

import numpy as np

PINNED_COMMIT = "a8bc2d54ff0ac92e78ff71431b1023eda42bf482"
RAW_BASE = (
    f"https://raw.githubusercontent.com/makehumancommunity/makehuman/{PINNED_COMMIT}/"
)
REPO = Path(__file__).resolve().parents[2]
PUBLIC = REPO / "ui" / "public" / "body"

# The Rust BodyRegion order (jaw / pain and the mesh share it).
REGIONS = [
    "abdominals",
    "abductors",
    "adductors",
    "biceps",
    "calves",
    "chest",
    "forearms",
    "glutes",
    "hamstrings",
    "lats",
    "lowerBack",
    "middleBack",
    "neck",
    "quadriceps",
    "shoulders",
    "traps",
    "triceps",
    "head",
    "hand",
    "foot",
    "elbow",
    "wrist",
    "knee",
    "ankle",
    "hip",
]
REGION_NAMES = {
    "abdominals": "Abdominals",
    "abductors": "Abductors",
    "adductors": "Adductors",
    "biceps": "Biceps",
    "calves": "Calves",
    "chest": "Chest",
    "forearms": "Forearms",
    "glutes": "Glutes",
    "hamstrings": "Hamstrings",
    "lats": "Lats",
    "lowerBack": "Lower back",
    "middleBack": "Middle back",
    "neck": "Neck",
    "quadriceps": "Quadriceps",
    "shoulders": "Shoulders",
    "traps": "Traps",
    "triceps": "Triceps",
    "head": "Head",
    "hand": "Hand",
    "foot": "Foot",
    "elbow": "Elbow",
    "wrist": "Wrist",
    "knee": "Knee",
    "ankle": "Ankle",
    "hip": "Hip",
}
RID = {name: i for i, name in enumerate(REGIONS)}

TARGET_FILES = []
for _sex in ("female", "male"):
    for _age in ("young", "old"):
        for _eth in ("african", "asian", "caucasian"):
            TARGET_FILES.append(
                f"makehuman/data/targets/macrodetails/{_eth}-{_sex}-{_age}.target"
            )
    for _age, _mus, _wt in (
        ("young", "averagemuscle", "averageweight"),
        ("young", "maxmuscle", "averageweight"),
        ("young", "minmuscle", "averageweight"),
        ("young", "averagemuscle", "maxweight"),
        ("young", "averagemuscle", "minweight"),
        ("old", "averagemuscle", "averageweight"),
    ):
        TARGET_FILES.append(
            f"makehuman/data/targets/macrodetails/universal-{_sex}-{_age}-{_mus}-{_wt}.target"
        )
    for _height in ("maxheight", "minheight"):
        TARGET_FILES.append(
            f"makehuman/data/targets/macrodetails/height/"
            f"{_sex}-young-averagemuscle-averageweight-{_height}.target"
        )
    for _age, _mus, _wt in (
        ("young", "averagemuscle", "averageweight"),
        ("young", "maxmuscle", "averageweight"),
        ("young", "minmuscle", "averageweight"),
        ("young", "averagemuscle", "maxweight"),
        ("young", "averagemuscle", "minweight"),
        ("old", "averagemuscle", "averageweight"),
    ):
        TARGET_FILES.append(
            f"makehuman/data/targets/macrodetails/proportions/"
            f"{_sex}-{_age}-{_mus}-{_wt}-idealproportions.target"
        )
RIG_FILES = [
    "makehuman/data/rigs/default.mhskel",
    "makehuman/data/rigs/default_weights.mhw",
]


def ensure_file(cache: Path, rel: str) -> Path:
    """Return the cached copy of `rel`, downloading it at the pinned commit."""
    if rel == "makehuman/data/3dobjs/base.obj":
        local = cache / "base.obj"
    else:
        local = cache / rel
    if local.exists() and local.stat().st_size > 0:
        return local
    local.parent.mkdir(parents=True, exist_ok=True)
    url = RAW_BASE + rel
    print(f"downloading {rel}", file=sys.stderr)
    with urllib.request.urlopen(url) as response:
        data = response.read()
    tmp = local.with_suffix(local.suffix + ".part")
    tmp.write_bytes(data)
    tmp.replace(local)
    return local


# ── Reading MakeHuman data ────────────────────────────────────────────────


def load_obj(cache: Path):
    path = ensure_file(cache, "makehuman/data/3dobjs/base.obj")
    verts = []
    groups = {}
    current = None
    with path.open("r", encoding="utf-8") as fd:
        for line in fd:
            if line.startswith("v "):
                parts = line.split()
                verts.append((float(parts[1]), float(parts[2]), float(parts[3])))
            elif line.startswith("g "):
                current = line.split()[1]
                groups.setdefault(current, [])
            elif line.startswith("f ") and current is not None:
                face = [int(token.split("/")[0]) - 1 for token in line.split()[1:]]
                groups[current].append(face)
    all_verts = np.asarray(verts, dtype=np.float64)
    body_faces = groups["body"]
    used = sorted({i for face in body_faces for i in face})
    assert used == list(range(used[0], used[0] + len(used))), "body vertices not contiguous"
    assert len(used) == 13380, f"expected 13380 body vertices, got {len(used)}"
    assert len(body_faces) == 13378, f"expected 13378 body quads, got {len(body_faces)}"
    assert used[0] == 0, "body vertices do not start at zero"
    base = all_verts[: len(used)].copy()

    triangles = []
    for face in body_faces:
        if len(face) == 4:
            triangles.append((face[0], face[1], face[2]))
            triangles.append((face[0], face[2], face[3]))
        elif len(face) == 3:
            triangles.append((face[0], face[1], face[2]))
        else:
            raise ValueError(f"unexpected face size {len(face)}")
    tris = np.asarray(triangles, dtype=np.int32)

    joints = {}
    for name, faces in groups.items():
        if not name.startswith("joint-"):
            continue
        idx = sorted({i for face in faces for i in face})
        joints[name] = all_verts[idx].mean(axis=0)
    return base, tris, joints


def load_target(cache: Path, rel: str, count: int = 13380) -> np.ndarray:
    path = cache / rel
    arr = np.zeros((count, 3), dtype=np.float64)
    indices = []
    values = []
    with path.open("r", encoding="utf-8") as fd:
        for line in fd:
            if not line or line[0] == "#":
                continue
            parts = line.split()
            if len(parts) != 4:
                continue
            index = int(parts[0])
            if index >= count:
                continue
            indices.append(index)
            values.append((float(parts[1]), float(parts[2]), float(parts[3])))
    if indices:
        arr[np.asarray(indices, dtype=np.int64)] += np.asarray(values, dtype=np.float64)
    return arr


def load_weights(cache: Path, count: int = 13380):
    path = ensure_file(cache, "makehuman/data/rigs/default_weights.mhw")
    doc = json.loads(path.read_text(encoding="utf-8"))
    bone = ["root"] * count
    best = np.zeros(count, dtype=np.float64)
    for name, rows in doc["weights"].items():
        for index, weight in rows:
            if index < count and weight > best[index]:
                best[index] = float(weight)
                bone[index] = name
    return bone


# ── Macro blending ────────────────────────────────────────────────────────


def build_shape(
    cache: Path,
    base: np.ndarray,
    *,
    sex: str,
    age: str = "young",
    muscle: str = "averagemuscle",
    weight: str = "averageweight",
    height: str = "average",
    proportions: str = "ideal",
) -> np.ndarray:
    """A shape in MakeHuman decimetres, blended from the pinned targets.

    MakeHuman's macro targets are complete deltas from the neutral base. Each
    file's active weight is the product of the macro values named in its
    filename (gender, age, ethnicity, muscle, weight, height, proportions).
    """
    shape = base.copy()
    for ethnic in ("african", "asian", "caucasian"):
        rel = f"makehuman/data/targets/macrodetails/{ethnic}-{sex}-{age}.target"
        shape += load_target(cache, rel) * (1.0 / 3.0)
    rel = (
        "makehuman/data/targets/macrodetails/"
        f"universal-{sex}-{age}-{muscle}-{weight}.target"
    )
    shape += load_target(cache, rel)
    if height in ("max", "min"):
        rel = (
            "makehuman/data/targets/macrodetails/height/"
            f"{sex}-{age}-{muscle}-{weight}-{height}height.target"
        )
        shape += load_target(cache, rel)
    if proportions == "ideal":
        rel = (
            "makehuman/data/targets/macrodetails/proportions/"
            f"{sex}-{age}-{muscle}-{weight}-idealproportions.target"
        )
        shape += load_target(cache, rel)
    return shape


def cell_centres(shape: np.ndarray, faces: np.ndarray):
    """Vertex normals and face normals, both outward (MakeHuman winding)."""
    fn = np.cross(
        shape[faces[:, 1]] - shape[faces[:, 0]],
        shape[faces[:, 2]] - shape[faces[:, 0]],
    )
    vn = np.zeros_like(shape)
    for k in range(3):
        np.add.at(vn, faces[:, k], fn)
    length = np.linalg.norm(vn, axis=1, keepdims=True)
    vn = vn / np.maximum(length, 1e-12)
    return vn


# ── Painting the regions ──────────────────────────────────────────────────


def assign_regions(shape: np.ndarray, normals: np.ndarray, bones, joints):
    count = len(shape)
    regions = np.full(count, 255, dtype=np.uint8)

    def joint(side: str, name: str) -> np.ndarray:
        """A joint centre for side 'L' or 'R', mirrored when only L exists."""
        prefix = "joint-l-" if side == "L" else "joint-r-"
        key = prefix + name
        if key in joints:
            return joints[key]
        left = joints["joint-l-" + name].copy()
        left[0] = -left[0]
        return left

    shoulder = {s: joint(s, "shoulder") for s in ("L", "R")}
    elbow = {s: joint(s, "elbow") for s in ("L", "R")}
    hand = {s: joint(s, "hand") for s in ("L", "R")}
    hip_joint = {s: joint(s, "upper-leg") for s in ("L", "R")}
    knee = {s: joint(s, "knee") for s in ("L", "R")}
    ankle = {s: joint(s, "ankle") for s in ("L", "R")}

    JAW_LINE = 6.05
    CHEST_BOTTOM = 3.1
    BACK_UPPER = 2.35
    TRAP_TOP = 4.45
    TRAP_HALF_WIDTH = 0.82
    LAT_MIN = 0.55
    KNEE_BAND = 0.84
    ANKLE_BAND = 0.84
    ELBOW_BAND = 0.25
    WRIST_BAND = 0.84
    SHOULDER_BAND = 0.23
    ABDUCTOR_T = 0.42
    ADDUCTOR_IN = -0.32
    ABDUCTOR_OUT = 0.20
    GLUTE_BOTTOM = -1.05

    head_bones = (
        "head",
        "jaw",
        "eye",
        "tongue",
        "levator",
        "oculi",
        "orbicularis",
        "oris",
        "risorius",
        "temporalis",
        "special",
    )
    neck_bones = ("neck01", "neck02", "neck03")
    clavicle_bones = ("clavicle", "shoulder01")
    upperarm_bones = ("upperarm01", "upperarm02")
    lowerarm_bones = ("lowerarm01", "lowerarm02")
    hand_bones = ("metacarpal", "finger")
    upperleg_bones = ("upperleg01", "upperleg02")
    lowerleg_bones = ("lowerleg01", "lowerleg02")
    spine_bones = ("spine01", "spine02", "spine03", "spine04", "spine05")
    pelvis_bones = ("pelvis",)

    # The centreline of each leg, measured from its own cross-section rather
    # than the hip and knee joints: an inner thigh reaches much further in
    # than the joint line, and using the joints painted half of it adductors.
    leg_centres = {}
    leg_bones = (
        "upperleg01",
        "upperleg02",
        "lowerleg01",
        "lowerleg02",
        "foot",
        "toe",
    )
    for side in ("L", "R"):
        sign = 1.0 if side == "L" else -1.0
        pts = []
        for i in range(count):
            bone = bones[i]
            if not bone.endswith("." + side):
                continue
            stem = bone.split(".")[0]
            if not stem.startswith(leg_bones):
                continue
            pts.append((shape[i, 1], sign * shape[i, 0]))
        if not pts:
            leg_centres[side] = (np.array([0.0, 1.0]), np.array([1.0, 1.0]))
            continue
        arr = np.asarray(pts)
        ymin, ymax = arr[:, 0].min(), arr[:, 0].max()
        # Half-decimetre slabs, each centred on the middle of its extremes.
        ys, xs = [], []
        step = 0.5
        start = math.floor(ymin / step) * step
        while start <= ymax:
            band = arr[(arr[:, 0] >= start) & (arr[:, 0] < start + step)]
            if len(band):
                ys.append(start + step / 2)
                xs.append((band[:, 1].min() + band[:, 1].max()) / 2)
            start += step
        if len(ys) < 2:
            centre = float(arr[:, 1].mean())
            leg_centres[side] = (np.array([ymin, ymax]), np.array([centre, centre]))
        else:
            leg_centres[side] = (np.asarray(ys), np.asarray(xs))

    def leg_centre(side, y):
        ys, xs = leg_centres[side]
        return float(np.interp(y, ys, xs))

    for i in range(count):
        p = shape[i]
        n = normals[i]
        x, y, z = p
        nz = n[2]
        bone = bones[i]
        stem = bone.split(".")[0]
        side = "L" if bone.endswith(".L") else "R" if bone.endswith(".R") else ""

        if stem in head_bones:
            rid = RID["head"]
        elif stem.startswith(head_bones) and stem not in neck_bones:
            rid = RID["head"]
        elif stem in neck_bones:
            rid = RID["head"] if y >= JAW_LINE else RID["neck"]
        elif stem.startswith(neck_bones):
            rid = RID["head"] if y >= JAW_LINE else RID["neck"]
        elif stem in clavicle_bones or stem.startswith(clavicle_bones):
            if nz < -0.10 and y > TRAP_TOP and abs(x) < 1.25:
                rid = RID["traps"]
            else:
                rid = RID["shoulders"]
        elif stem in upperarm_bones or stem.startswith(upperarm_bones):
            s = shoulder[side]
            e = elbow[side]
            axis = e - s
            t = float(np.dot(p - s, axis) / max(np.dot(axis, axis), 1e-9))
            if t < SHOULDER_BAND:
                rid = RID["shoulders"]
            else:
                rid = RID["biceps"] if nz >= 0.0 else RID["triceps"]
        elif stem in lowerarm_bones or stem.startswith(lowerarm_bones):
            e = elbow[side]
            w = hand[side]
            axis = w - e
            t = float(np.dot(p - e, axis) / max(np.dot(axis, axis), 1e-9))
            if t < ELBOW_BAND:
                rid = RID["elbow"]
            elif t > WRIST_BAND:
                rid = RID["wrist"]
            else:
                rid = RID["forearms"]
        elif stem == "wrist":
            rid = RID["wrist"]
        elif stem in hand_bones or stem.startswith(hand_bones):
            rid = RID["hand"]
        elif stem in upperleg_bones or stem.startswith(upperleg_bones):
            h = hip_joint[side]
            k = knee[side]
            axis = k - h
            t = float(np.dot(p - h, axis) / max(np.dot(axis, axis), 1e-9))
            lateral = (x if side == "L" else -x) - leg_centre(side, y)
            if t > KNEE_BAND:
                rid = RID["knee"]
            elif nz < 0.0 and y > GLUTE_BOTTOM:
                rid = RID["glutes"]
            elif t < ABDUCTOR_T and lateral > ABDUCTOR_OUT:
                rid = RID["abductors"]
            elif lateral < ADDUCTOR_IN:
                rid = RID["adductors"]
            else:
                rid = RID["quadriceps"] if nz >= 0.0 else RID["hamstrings"]
        elif stem in lowerleg_bones or stem.startswith(lowerleg_bones):
            k = knee[side]
            a = ankle[side]
            axis = a - k
            t = float(np.dot(p - k, axis) / max(np.dot(axis, axis), 1e-9))
            rid = RID["ankle"] if t > ANKLE_BAND else RID["calves"]
        elif stem in ("foot", "toe") or stem.startswith("foot") or stem.startswith("toe"):
            rid = RID["foot"]
        elif stem == "breast":
            rid = RID["chest"]
        elif stem in pelvis_bones or stem.startswith(pelvis_bones):
            if nz < -0.25:
                rid = RID["glutes"]
            elif abs(x) > 0.85:
                rid = RID["hip"]
            elif y > 0.05:
                rid = RID["abdominals"]
            else:
                rid = RID["hip"]
        elif stem in spine_bones or stem.startswith(spine_bones) or stem == "root":
            if y < 1.5 and abs(x) > 1.02 and nz > -0.3:
                rid = RID["hip"]
            elif nz >= 0.0:
                rid = RID["chest"] if y >= CHEST_BOTTOM else RID["abdominals"]
            else:
                if y >= BACK_UPPER:
                    if y >= TRAP_TOP and abs(x) < TRAP_HALF_WIDTH:
                        rid = RID["traps"]
                    elif abs(x) > LAT_MIN:
                        rid = RID["lats"]
                    else:
                        rid = RID["middleBack"]
                else:
                    rid = RID["lowerBack"]
        else:
            # Anything unclassified falls back by position: head/neck above
            # the shoulders, otherwise the middle of the torso.
            if y >= JAW_LINE:
                rid = RID["head"]
            elif nz >= 0:
                rid = RID["chest"] if y >= CHEST_BOTTOM else RID["abdominals"]
            else:
                rid = RID["middleBack"]
        regions[i] = rid
    return regions


# ── PNG debug images ──────────────────────────────────────────────────────

FONT_5X7 = {
    "A": ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
    "B": ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
    "C": ["01110", "10001", "10000", "10000", "10000", "10001", "01110"],
    "D": ["11110", "10001", "10001", "10001", "10001", "10001", "11110"],
    "E": ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
    "F": ["11111", "10000", "10000", "11110", "10000", "10000", "10000"],
    "G": ["01110", "10001", "10000", "10111", "10001", "10001", "01111"],
    "H": ["10001", "10001", "10001", "11111", "10001", "10001", "10001"],
    "I": ["01110", "00100", "00100", "00100", "00100", "00100", "01110"],
    "J": ["00111", "00010", "00010", "00010", "00010", "10010", "01100"],
    "K": ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
    "L": ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
    "M": ["10001", "11011", "10101", "10101", "10001", "10001", "10001"],
    "N": ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
    "O": ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
    "P": ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
    "Q": ["01110", "10001", "10001", "10001", "10101", "10010", "01101"],
    "R": ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
    "S": ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
    "T": ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
    "U": ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
    "V": ["10001", "10001", "10001", "10001", "10001", "01010", "00100"],
    "W": ["10001", "10001", "10001", "10101", "10101", "11011", "10001"],
    "X": ["10001", "10001", "01010", "00100", "01010", "10001", "10001"],
    "Y": ["10001", "10001", "01010", "00100", "00100", "00100", "00100"],
    "Z": ["11111", "00001", "00010", "00100", "01000", "10000", "11111"],
    "0": ["01110", "10001", "10011", "10101", "11001", "10001", "01110"],
    "1": ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
    "2": ["01110", "10001", "00001", "00010", "00100", "01000", "11111"],
    "3": ["11110", "00001", "00001", "01110", "00001", "00001", "11110"],
    "4": ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
    "5": ["11111", "10000", "10000", "11110", "00001", "00001", "11110"],
    "6": ["01110", "10000", "10000", "11110", "10001", "10001", "01110"],
    "7": ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
    "8": ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
    "9": ["01110", "10001", "10001", "01111", "00001", "00001", "01110"],
    "-": ["00000", "00000", "00000", "11111", "00000", "00000", "00000"],
    "/": ["00001", "00010", "00010", "00100", "01000", "01000", "10000"],
    " ": ["00000", "00000", "00000", "00000", "00000", "00000", "00000"],
}


def write_png(path: Path, rgb: np.ndarray):
    height, width, _ = rgb.shape
    raw = bytearray()
    for row in rgb:
        raw.append(0)
        raw.extend(row.tobytes())

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 6))
    png += chunk(b"IEND", b"")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(png)


def draw_text(img: np.ndarray, x: int, y: int, text: str, colour=(20, 20, 20), scale=2):
    for ch in text.upper():
        glyph = FONT_5X7.get(ch, FONT_5X7[" "])
        for gy, row in enumerate(glyph):
            for gx, bit in enumerate(row):
                if bit == "1":
                    x0 = x + gx * scale
                    y0 = y + gy * scale
                    img[y0 : y0 + scale, x0 : x0 + scale] = colour
        x += 6 * scale
    return x


def fill_rect(img: np.ndarray, x: int, y: int, w: int, h: int, colour):
    img[y : y + h, x : x + w] = colour


def palette(count: int):
    colours = []
    for i in range(count):
        # Golden-angle hue stepping keeps neighbouring regions distinct.
        h = (i * 0.61803398875) % 1.0
        s = 0.72 if i % 2 == 0 else 0.58
        v = 0.92 if i % 3 else 0.78
        r, g, b = colorsys_hsv(h, s, v)
        colours.append((int(r * 255), int(g * 255), int(b * 255)))
    return colours


def colorsys_hsv(h, s, v):
    i = int(h * 6) % 6
    f = h * 6 - int(h * 6)
    p = v * (1 - s)
    q = v * (1 - f * s)
    t = v * (1 - (1 - f) * s)
    if i == 0:
        return v, t, p
    if i == 1:
        return q, v, p
    if i == 2:
        return p, v, t
    if i == 3:
        return p, q, v
    if i == 4:
        return t, p, v
    return v, p, q


def rasterise(
    verts_m,
    tris,
    width,
    height,
    view,
    face_colours=None,
    bg=(246, 245, 241),
    pad=18,
    bounds=None,
):
    """Orthographic z-buffered render. `view` is front/back/left."""
    img = np.empty((height, width, 3), dtype=np.uint8)
    img[:] = bg
    zbuf = np.full((height, width), -1e9, dtype=np.float32)

    # Fit the mesh into the canvas.
    if view == "front":
        sx, sy, depth = verts_m[:, 0], verts_m[:, 1], verts_m[:, 2]
    elif view == "back":
        sx, sy, depth = -verts_m[:, 0], verts_m[:, 1], -verts_m[:, 2]
    elif view == "left":
        sx, sy, depth = verts_m[:, 2], verts_m[:, 1], verts_m[:, 0]
    else:  # right
        sx, sy, depth = -verts_m[:, 2], verts_m[:, 1], -verts_m[:, 0]
    if bounds is None:
        xmin, xmax = float(sx.min()), float(sx.max())
        ymin, ymax = float(sy.min()), float(sy.max())
    else:
        xmin, xmax, ymin, ymax = bounds
    usable_w = max(width - 2 * pad, 1)
    usable_h = max(height - 2 * pad, 1)
    scale = min(usable_w / max(xmax - xmin, 1e-9), usable_h / max(ymax - ymin, 1e-9))
    px = (sx - (xmin + xmax) / 2) * scale + width / 2
    py = height / 2 - (sy - (ymin + ymax) / 2) * scale
    pz = depth

    # Face normals for lighting when no colour is given.
    fn = np.cross(
        verts_m[tris[:, 1]] - verts_m[tris[:, 0]],
        verts_m[tris[:, 2]] - verts_m[tris[:, 0]],
    )
    fn_len = np.linalg.norm(fn, axis=1, keepdims=True)
    fn = fn / np.maximum(fn_len, 1e-12)

    if view == "front":
        light = np.array([-0.35, 0.45, 0.82])
    elif view == "back":
        light = np.array([0.35, 0.45, -0.82])
    elif view == "left":
        light = np.array([0.82, 0.45, -0.35])
    else:
        light = np.array([-0.82, 0.45, 0.35])
    light = light / np.linalg.norm(light)

    for fi in range(len(tris)):
        i0, i1, i2 = tris[fi]
        x0, y0, z0 = px[i0], py[i0], pz[i0]
        x1, y1, z1 = px[i1], py[i1], pz[i1]
        x2, y2, z2 = px[i2], py[i2], pz[i2]
        minx = max(int(math.floor(min(x0, x1, x2))), 0)
        maxx = min(int(math.ceil(max(x0, x1, x2))), width - 1)
        miny = max(int(math.floor(min(y0, y1, y2))), 0)
        maxy = min(int(math.ceil(max(y0, y1, y2))), height - 1)
        if minx > maxx or miny > maxy:
            continue
        denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2)
        if abs(denom) < 1e-9:
            continue
        yy, xx = np.mgrid[miny : maxy + 1, minx : maxx + 1]
        w0 = ((y1 - y2) * (xx - x2) + (x2 - x1) * (yy - y2)) / denom
        w1 = ((y2 - y0) * (xx - x2) + (x0 - x2) * (yy - y2)) / denom
        w2 = 1.0 - w0 - w1
        inside = (w0 >= -1e-4) & (w1 >= -1e-4) & (w2 >= -1e-4)
        if not inside.any():
            continue
        zz = w0 * z0 + w1 * z1 + w2 * z2
        sub = zbuf[miny : maxy + 1, minx : maxx + 1]
        mask = inside & (zz > sub)
        if not mask.any():
            continue
        if face_colours is None:
            shade = 0.35 + 0.65 * max(0.0, float(np.dot(fn[fi], light)))
            base = np.array([208, 139, 91], dtype=np.float32)
            colour = tuple(int(c) for c in np.clip(base * shade, 0, 255))
        else:
            colour = face_colours[fi]
        sub[mask] = zz[mask]
        img[miny : maxy + 1, minx : maxx + 1][mask] = colour
    return img


def render_region_sheet(verts_dm, tris, regions, out_dir: Path):
    verts_m = verts_dm / 10.0
    colours = palette(len(REGIONS))
    face_colours = []
    for tri in tris:
        rids = [int(regions[i]) for i in tri]
        # Pick the region most common on the face; tie goes to the first.
        pick = max(set(rids), key=rids.count)
        face_colours.append(colours[pick] if pick < len(colours) else (170, 170, 170))

    body_w, body_h = 460, 620
    legend_cols = 3
    rows = math.ceil(len(REGIONS) / legend_cols)
    legend_h = rows * 22 + 24
    for view in ("front", "back", "left"):
        body = rasterise(verts_m, tris, body_w, body_h, view, face_colours)
        img = np.full((body_h + legend_h, body_w, 3), (246, 245, 241), dtype=np.uint8)
        img[:body_h] = body
        draw_text(img, 10, 6, view.upper(), (40, 40, 40), 2)
        for r, name in enumerate(REGIONS):
            col = r % legend_cols
            row = r // legend_cols
            x = 10 + col * (body_w // legend_cols)
            y = body_h + 10 + row * 22
            fill_rect(img, x, y, 14, 14, colours[r])
            draw_text(img, x + 20, y, name, (30, 30, 30), 2)
        suffix = "side" if view == "left" else view
        path = out_dir / f"regions-{suffix}.png"
        write_png(path, img)
        print(f"wrote {path}")


def render_shapes_sheet(shapes, tris, out_dir: Path):
    cols = 8
    labels = [
        ("female", "FEMALE BASE"),
        ("f_old", "F OLD"),
        ("f_heavy", "F HEAVY"),
        ("f_light", "F LIGHT"),
        ("f_muscular", "F MUSC"),
        ("f_slight", "F SLIGHT"),
        ("f_tall", "F TALL"),
        ("f_short", "F SHORT"),
        ("male", "MALE BASE"),
        ("m_old", "M OLD"),
        ("m_heavy", "M HEAVY"),
        ("m_light", "M LIGHT"),
        ("m_muscular", "M MUSC"),
        ("m_slight", "M SLIGHT"),
        ("m_tall", "M TALL"),
        ("m_short", "M SHORT"),
    ]
    cell_w, cell_h = 150, 250
    label_h = 18
    rows = 2
    img = np.full(
        (rows * (cell_h + label_h), cols * cell_w, 3), (246, 245, 241), dtype=np.uint8
    )
    all_pts = np.concatenate([shapes[key] / 10.0 for key, _ in labels], axis=0)
    bounds = (
        float(all_pts[:, 0].min()),
        float(all_pts[:, 0].max()),
        float(all_pts[:, 1].min()),
        float(all_pts[:, 1].max()),
    )
    for idx, (key, text) in enumerate(labels):
        row = idx // cols
        col = idx % cols
        body = rasterise(
            shapes[key] / 10.0,
            tris,
            cell_w,
            cell_h,
            "front",
            None,
            bg=(246, 245, 241),
            pad=8,
            bounds=bounds,
        )
        y0 = row * (cell_h + label_h)
        x0 = col * cell_w
        img[y0 : y0 + cell_h, x0 : x0 + cell_w] = body
        draw_text(img, x0 + 4, y0 + cell_h + 3, text, (30, 30, 30), 1)
    path = out_dir / "shapes.png"
    write_png(path, img)
    print(f"wrote {path}")


# ── glTF / GLB ────────────────────────────────────────────────────────────


def quantise(values: np.ndarray):
    q = np.rint(values * 32767.0).astype(np.int32)
    q = np.clip(q, -32767, 32767).astype(np.int16)
    return q


def write_glb(
    path: Path,
    base_m: np.ndarray,
    deltas_m: list,
    target_names: list,
    regions: np.ndarray,
    tris: np.ndarray,
):
    bbox_min = base_m.min(axis=0)
    bbox_max = base_m.max(axis=0)
    centre = (bbox_min + bbox_max) / 2.0
    half = np.abs(base_m - centre).max()
    node_scale = float(half)
    q_base = quantise((base_m - centre) / node_scale)
    q_deltas = [quantise(delta / node_scale) for delta in deltas_m]

    indices = tris.astype(np.uint16).reshape(-1)
    region_bytes = regions.astype(np.uint8)

    # Binary buffer: base positions, regions, indices, then each target.
    chunks = []
    views = []
    accessors = []

    def add_view(data: bytes, target=None):
        offset = sum(len(c) for c in chunks)
        padding = (-offset) % 4
        if padding:
            chunks.append(b"\x00" * padding)
            offset += padding
        chunks.append(data)
        view = {
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": len(data),
        }
        if target is not None:
            view["target"] = target
        views.append(view)
        return len(views) - 1

    # Base POSITION (normalized SHORT).
    base_view = add_view(q_base.astype("<i2").tobytes(), 34962)
    accessors.append(
        {
            "bufferView": base_view,
            "componentType": 5122,
            "normalized": True,
            "count": int(len(q_base)),
            "type": "VEC3",
            "min": [int(v) for v in q_base.min(axis=0)],
            "max": [int(v) for v in q_base.max(axis=0)],
        }
    )
    pos_accessor = len(accessors) - 1

    # Custom _REGION attribute.
    region_view = add_view(region_bytes.tobytes(), 34962)
    accessors.append(
        {
            "bufferView": region_view,
            "componentType": 5121,
            "normalized": False,
            "count": int(len(region_bytes)),
            "type": "SCALAR",
        }
    )
    region_accessor = len(accessors) - 1

    # Indices UNSIGNED_SHORT (13,380 vertices < 65,536).
    index_view = add_view(indices.astype("<u2").tobytes(), 34963)
    accessors.append(
        {
            "bufferView": index_view,
            "componentType": 5123,
            "count": int(len(indices)),
            "type": "SCALAR",
        }
    )
    index_accessor = len(accessors) - 1

    targets = []
    for q_delta in q_deltas:
        view = add_view(q_delta.astype("<i2").tobytes(), 34962)
        accessors.append(
            {
                "bufferView": view,
                "componentType": 5122,
                "normalized": True,
                "count": int(len(q_delta)),
                "type": "VEC3",
                "min": [int(v) for v in q_delta.min(axis=0)],
                "max": [int(v) for v in q_delta.max(axis=0)],
            }
        )
        targets.append({"POSITION": len(accessors) - 1})

    total_len = sum(len(c) for c in chunks)
    binary = b"".join(chunks)

    doc = {
        "asset": {
            "version": "2.0",
            "generator": "Jatayu scripts/body/build.py (MakeHuman CC0 assets)",
        },
        "extensionsUsed": ["KHR_mesh_quantization"],
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [
            {
                "mesh": 0,
                "name": "body",
                "translation": [float(v) for v in centre],
                "scale": [node_scale, node_scale, node_scale],
            }
        ],
        "meshes": [
            {
                "name": "body",
                "primitives": [
                    {
                        "attributes": {"POSITION": pos_accessor, "_REGION": region_accessor},
                        "indices": index_accessor,
                        "targets": targets,
                    }
                ],
                "weights": [0.0] * len(targets),
                "extras": {"targetNames": target_names},
            }
        ],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": total_len}],
    }
    json_bytes = json.dumps(doc, separators=(",", ":")).encode("utf-8")
    json_pad = (-len(json_bytes)) % 4
    json_chunk = json_bytes + b" " * json_pad
    bin_pad = (-total_len) % 4
    bin_chunk = binary + b"\x00" * bin_pad

    total = 12 + 8 + len(json_chunk) + 8 + len(bin_chunk)
    with path.open("wb") as fd:
        fd.write(struct.pack("<4sII", b"glTF", 2, total))
        fd.write(struct.pack("<I4s", len(json_chunk), b"JSON"))
        fd.write(json_chunk)
        fd.write(struct.pack("<I4s", len(bin_chunk), b"BIN\x00"))
        fd.write(bin_chunk)
    return node_scale, centre


def self_check_glb(
    path: Path,
    base_m: np.ndarray,
    deltas_m: list,
    target_names: list,
    regions: np.ndarray,
    tris: np.ndarray,
):
    raw = path.read_bytes()
    magic, version, length = struct.unpack_from("<4sII", raw, 0)
    assert magic == b"glTF" and version == 2 and length == len(raw)
    offset = 12
    json_len, json_tag = struct.unpack_from("<I4s", raw, offset)
    assert json_tag == b"JSON"
    doc = json.loads(raw[offset + 8 : offset + 8 + json_len].decode("utf-8"))
    offset += 8 + json_len
    bin_len, bin_tag = struct.unpack_from("<I4s", raw, offset)
    assert bin_tag == b"BIN\x00"
    binary = raw[offset + 8 : offset + 8 + bin_len]

    def read_accessor(index):
        acc = doc["accessors"][index]
        view = doc["bufferViews"][acc["bufferView"]]
        dtype = {
            5121: "<u1",
            5123: "<u2",
            5122: "<i2",
        }[acc["componentType"]]
        item = 3 if acc["type"] == "VEC3" else 1
        arr = np.frombuffer(
            binary,
            dtype=dtype,
            count=acc["count"] * item,
            offset=view["byteOffset"],
        )
        return arr.reshape((acc["count"], item)) if item > 1 else arr

    node = doc["nodes"][0]
    t = np.asarray(node["translation"], dtype=np.float64)
    s = float(node["scale"][0])
    prim = doc["meshes"][0]["primitives"][0]
    q_pos = read_accessor(prim["attributes"]["POSITION"]).astype(np.float64) / 32767.0
    deq_pos = t + s * q_pos
    pos_err = float(np.abs(deq_pos - base_m).max())
    assert pos_err < 1e-4, f"base position error {pos_err}"
    reg = read_accessor(prim["attributes"]["_REGION"])
    assert np.array_equal(reg, regions), "regions round-trip mismatch"
    idx = read_accessor(prim["indices"]).astype(np.int64).reshape(-1, 3)
    assert np.array_equal(idx, tris), "index round-trip mismatch"
    assert doc["meshes"][0]["extras"]["targetNames"] == target_names
    max_err = 0.0
    for j, target in enumerate(prim["targets"]):
        q_delta = read_accessor(target["POSITION"]).astype(np.float64) / 32767.0
        deq = s * q_delta
        err = float(np.abs(deq - deltas_m[j]).max())
        max_err = max(max_err, err)
        assert err < 1e-4, f"target {target_names[j]} error {err}"
    print(
        f"self-check passed: positions {pos_err * 1000:.4f} mm, "
        f"targets {max_err * 1000:.4f} mm, regions and indices match"
    )


# ── Main ──────────────────────────────────────────────────────────────────


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", default="~/.cache/jatayu-body")
    args = parser.parse_args()
    cache = Path(os.path.expanduser(args.cache)).resolve()
    cache.mkdir(parents=True, exist_ok=True)

    ensure_file(cache, "makehuman/data/3dobjs/base.obj")
    for rel in RIG_FILES + TARGET_FILES:
        ensure_file(cache, rel)

    base_obj, tris, joints = load_obj(cache)
    bones = load_weights(cache)

    # Base shape: female, age 25 (young), average muscle/weight/height,
    # ideal proportions, ethnic mix 1/3 each.
    female_base = build_shape(cache, base_obj, sex="female")
    male_base = build_shape(cache, base_obj, sex="male")

    shapes_dm = {
        "female": female_base,
        "male": male_base,
        "f_old": build_shape(cache, base_obj, sex="female", age="old"),
        "f_heavy": build_shape(cache, base_obj, sex="female", weight="maxweight"),
        "f_light": build_shape(cache, base_obj, sex="female", weight="minweight"),
        "f_muscular": build_shape(cache, base_obj, sex="female", muscle="maxmuscle"),
        "f_slight": build_shape(cache, base_obj, sex="female", muscle="minmuscle"),
        "f_tall": build_shape(cache, base_obj, sex="female", height="max"),
        "f_short": build_shape(cache, base_obj, sex="female", height="min"),
        "m_old": build_shape(cache, base_obj, sex="male", age="old"),
        "m_heavy": build_shape(cache, base_obj, sex="male", weight="maxweight"),
        "m_light": build_shape(cache, base_obj, sex="male", weight="minweight"),
        "m_muscular": build_shape(cache, base_obj, sex="male", muscle="maxmuscle"),
        "m_slight": build_shape(cache, base_obj, sex="male", muscle="minmuscle"),
        "m_tall": build_shape(cache, base_obj, sex="male", height="max"),
        "m_short": build_shape(cache, base_obj, sex="male", height="min"),
    }

    def height_cm(shape_dm):
        return float((shape_dm[:, 1].max() - shape_dm[:, 1].min()) * 10.0)

    heights = {
        "female": {
            "min": round(height_cm(shapes_dm["f_short"]), 1),
            "base": round(height_cm(female_base), 1),
            "max": round(height_cm(shapes_dm["f_tall"]), 1),
        },
        "male": {
            "min": round(height_cm(shapes_dm["m_short"]), 1),
            "base": round(height_cm(male_base), 1),
            "max": round(height_cm(shapes_dm["m_tall"]), 1),
        },
    }
    print("heights (cm):", json.dumps(heights))

    # Region painting on the exported base (female, young, average).
    normals = cell_centres(female_base, tris)
    regions = assign_regions(female_base, normals, bones, joints)
    counts = {REGIONS[r]: int((regions == r).sum()) for r in range(len(REGIONS))}
    none_count = int((regions == 255).sum())
    print("region vertex counts:", counts, "none:", none_count)

    # Target deltas are from each sex's own base, in metres.
    target_defs = [
        ("male", male_base - female_base),
        ("f_old", shapes_dm["f_old"] - female_base),
        ("f_heavy", shapes_dm["f_heavy"] - female_base),
        ("f_light", shapes_dm["f_light"] - female_base),
        ("f_muscular", shapes_dm["f_muscular"] - female_base),
        ("f_slight", shapes_dm["f_slight"] - female_base),
        ("f_tall", shapes_dm["f_tall"] - female_base),
        ("f_short", shapes_dm["f_short"] - female_base),
        ("m_old", shapes_dm["m_old"] - male_base),
        ("m_heavy", shapes_dm["m_heavy"] - male_base),
        ("m_light", shapes_dm["m_light"] - male_base),
        ("m_muscular", shapes_dm["m_muscular"] - male_base),
        ("m_slight", shapes_dm["m_slight"] - male_base),
        ("m_tall", shapes_dm["m_tall"] - male_base),
        ("m_short", shapes_dm["m_short"] - male_base),
    ]
    target_names = [name for name, _ in target_defs]
    deltas_m = [delta / 10.0 for _, delta in target_defs]
    base_m = female_base / 10.0

    PUBLIC.mkdir(parents=True, exist_ok=True)
    glb_path = PUBLIC / "body.glb"
    node_scale, centre = write_glb(
        glb_path, base_m, deltas_m, target_names, regions, tris
    )
    self_check_glb(glb_path, base_m, deltas_m, target_names, regions, tris)
    print(f"wrote {glb_path} ({glb_path.stat().st_size / 1e6:.3f} MB)")

    # Region centres and outward normals, plus heart/lungs anchors.
    regions_json = []
    centres = {}
    for r, name in enumerate(REGIONS):
        mask = regions == r
        if mask.any():
            centre_r = base_m[mask].mean(axis=0)
            normal_r = normals[mask].mean(axis=0)
            length = float(np.linalg.norm(normal_r))
            normal_r = normal_r / max(length, 1e-9)
        else:
            centre_r = np.zeros(3)
            normal_r = np.array([0.0, 0.0, 1.0])
        centres[name] = centre_r
        regions_json.append(
            {
                "region": name,
                "name": REGION_NAMES[name],
                "centre": [round(float(v), 4) for v in centre_r],
                "normal": [round(float(v), 4) for v in normal_r],
            }
        )
    # Inside the chest: heart slightly to the person's left (+x), lungs
    # centred a little higher on the right of the heart.
    chest_mask = regions == RID["chest"]
    chest_pts = base_m[chest_mask]
    chest_centre = chest_pts.mean(axis=0)
    chest_min = chest_pts.min(axis=0)
    chest_max = chest_pts.max(axis=0)
    heart = np.array(
        [
            chest_centre[0] + 0.035,
            chest_centre[1] + 0.03,
            min(chest_centre[2], (chest_min[2] + chest_max[2]) / 2.0 - 0.02),
        ]
    )
    lungs = np.array(
        [
            chest_centre[0] - 0.02,
            chest_centre[1] + 0.07,
            min(chest_centre[2], (chest_min[2] + chest_max[2]) / 2.0 - 0.03),
        ]
    )

    body_json = {
        "targetNames": target_names,
        "heights": heights,
        "regions": regions_json,
        "anchors": {
            "heart": [round(float(v), 4) for v in heart],
            "lungs": [round(float(v), 4) for v in lungs],
        },
        "leftAxis": "+x",
    }
    (PUBLIC / "body.json").write_text(
        json.dumps(body_json, indent=2) + "\n", encoding="utf-8"
    )
    (PUBLIC / "LICENSE.txt").write_text(
        "Body mesh and shape targets from MakeHuman (makehumancommunity.org), "
        "CC0 1.0. Derived by scripts/body/build.py.\n",
        encoding="utf-8",
    )

    # Debug PNGs in the cache directory.
    render_region_sheet(female_base, tris, regions, cache)
    render_shapes_sheet(
        {
            "female": shapes_dm["female"],
            "male": shapes_dm["male"],
            "f_old": shapes_dm["f_old"],
            "f_heavy": shapes_dm["f_heavy"],
            "f_light": shapes_dm["f_light"],
            "f_muscular": shapes_dm["f_muscular"],
            "f_slight": shapes_dm["f_slight"],
            "f_tall": shapes_dm["f_tall"],
            "f_short": shapes_dm["f_short"],
            "m_old": shapes_dm["m_old"],
            "m_heavy": shapes_dm["m_heavy"],
            "m_light": shapes_dm["m_light"],
            "m_muscular": shapes_dm["m_muscular"],
            "m_slight": shapes_dm["m_slight"],
            "m_tall": shapes_dm["m_tall"],
            "m_short": shapes_dm["m_short"],
        },
        tris,
        cache,
    )


if __name__ == "__main__":
    main()
