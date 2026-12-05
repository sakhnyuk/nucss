"""Pixel diff of two screenshot folders: prints, per file, how many pixels differ and their bounding box.

Usage: python scripts/diff-shots.py <dir A> <dir B> [<dir for diff images>]
"""
import sys
from pathlib import Path

from PIL import Image, ImageChops

a_dir, b_dir = Path(sys.argv[1]), Path(sys.argv[2])
out = Path(sys.argv[3]) if len(sys.argv) > 3 else None
for a_path in sorted(a_dir.glob("*.png")):
    b_path = b_dir / a_path.name
    a, b = Image.open(a_path).convert("RGB"), Image.open(b_path).convert("RGB")
    if a.size != b.size:
        print(f"{a_path.name}: sizes differ {a.size} vs {b.size}")
        continue
    diff = ImageChops.difference(a, b)
    mask = diff.convert("L").point(lambda v: 255 if v > 0 else 0)
    changed = sum(1 for v in mask.getdata() if v)
    print(f"{a_path.name}: {changed} of {a.size[0] * a.size[1]} pixels differ, bbox {mask.getbbox()}")
    if out and changed:
        out.mkdir(parents=True, exist_ok=True)
        Image.composite(Image.new("RGB", a.size, (255, 0, 0)), b, mask).save(out / a_path.name)
