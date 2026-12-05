#!/usr/bin/env python3
"""Reads screenshots of the gallery's "Frozen" page (bench/src/gallery/pages/MotionFrozenPage.tsx) and compares two of them.

  scripts/motion-frozen.py <screenshot.png>                 the boxes of one screenshot
  scripts/motion-frozen.py <a.png> <b.png> [--tolerance N]  the boxes that differ between two

The page shows keyframe animations paused at exact moments: 18 rows of five boxes (each row an animation at 0, 25,
50, 75 and 99.9 % of its time; the first row the ends of an animation's time: at its end with a fill and without,
past its end, before its start with a backwards fill and without). A screenshot of it on Android and one on iOS,
both of a 440 pt wide screen, should show the same boxes. For every box this prints where its drawing is
in its cell (x, y, width, height in points, from the pixels that differ from the row's background), how much of that
rectangle is filled (a rounder corner fills less), and the color in its middle.

The rows are found from the page's magenta bar, so status bars and the gallery's chrome (which differ per platform,
as fonts do) don't matter. A shadow or an outline that leaves its cell is cut at the cell.

Needs ffmpeg (to decode the PNG) and nothing else. Exit code 1 when two screenshots differ beyond the tolerance
(points for the geometry, 8-bit levels × 4 for the color, 0.04 × tolerance for the fill).
"""
import subprocess
import sys

ROWS = ['end', 'move', 'turn', 'scale', 'list', 'fade', 'tint', 'glass', 'round', 'leaf', 'shadow', 'ring', 'ease', 'steps',
        'alt', 'rev', 'mix', 'add']
# The moment a column shows; the first row's five boxes are five cases instead (the page's CSS names them).
MOMENTS = ['0 %', '25 %', '50 %', '75 %', '99.9 %']
PAGE_WIDTH = 440.0   # points across the screen
MARK = 6.0           # the magenta bar's height
ROW = 30.0
CELL = 80.0


def decode(path):
    probe = subprocess.run(['ffprobe', '-v', 'error', '-select_streams', 'v:0', '-show_entries', 'stream=width,height',
                            '-of', 'csv=p=0', path], capture_output=True, text=True, check=True).stdout.strip()
    width, height = (int(v) for v in probe.split(','))
    raw = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'],
                         capture_output=True, check=True).stdout
    return width, height, raw


def read(path):
    width, height, raw = decode(path)
    scale = width / PAGE_WIDTH

    def pixel(x, y):
        i = (y * width + x) * 3
        return raw[i], raw[i + 1], raw[i + 2]

    def magenta(x, y):
        r, g, b = pixel(x, y)
        return r > 230 and g < 40 and b > 230

    # The mark: the first row of pixels with a long magenta run.
    mark = None
    for y in range(height):
        xs = [x for x in range(0, width, 4) if magenta(x, y)]
        if len(xs) * 4 > width * 0.5:
            left = xs[0]
            while left > 0 and magenta(left - 1, y):
                left -= 1
            mark = (left, y)
            break
    if mark is None:
        sys.exit(f'{path}: no magenta bar: is the Frozen page on screen?')
    x0, top = mark
    y0 = top + MARK * scale
    boxes = {}
    for r, name in enumerate(ROWS):
        for c in range(5):
            cx0 = int(round(x0 + c * CELL * scale))
            cy0 = int(round(y0 + r * ROW * scale))
            cx1 = int(round(x0 + (c + 1) * CELL * scale))
            cy1 = int(round(y0 + (r + 1) * ROW * scale))
            if cy1 > height:
                sys.exit(f'{path}: row {name} is below the screenshot')
            # The row's background: the cell's top right corner, where no box reaches.
            bg = pixel(cx1 - 2, cy0 + 1)
            xs, ys, filled = [], [], 0
            for y in range(cy0, cy1):
                for x in range(cx0, cx1):
                    p = pixel(x, y)
                    if abs(p[0] - bg[0]) + abs(p[1] - bg[1]) + abs(p[2] - bg[2]) > 30:
                        xs.append(x)
                        ys.append(y)
                        filled += 1
            if not xs:
                boxes[(name, c)] = None
                continue
            bx0, bx1, by0, by1 = min(xs), max(xs) + 1, min(ys), max(ys) + 1
            mx, my = (bx0 + bx1) // 2, (by0 + by1) // 2
            n = max(int(scale), 1)
            sums = [0, 0, 0]
            for y in range(my - n, my + n):
                for x in range(mx - n, mx + n):
                    p = pixel(x, y)
                    for i in range(3):
                        sums[i] += p[i]
            count = (2 * n) ** 2
            boxes[(name, c)] = {
                'x': (bx0 - cx0) / scale, 'y': (by0 - cy0) / scale, 'w': (bx1 - bx0) / scale, 'h': (by1 - by0) / scale,
                'fill': filled / ((bx1 - bx0) * (by1 - by0)), 'color': tuple(round(s / count) for s in sums),
            }
    return boxes


def text(b):
    if b is None:
        return 'nothing drawn'
    return (f"x {b['x']:5.1f} y {b['y']:4.1f} w {b['w']:5.1f} h {b['h']:5.1f} fill {b['fill']:.2f} "
            f"color #{b['color'][0]:02x}{b['color'][1]:02x}{b['color'][2]:02x}")


def label(name, c):
    return f'case {c}' if name == 'end' else MOMENTS[c]


def differs(a, b, tolerance):
    if a is None or b is None:
        return a is not b
    if any(abs(a[k] - b[k]) > tolerance for k in ('x', 'y', 'w', 'h')):
        return True
    if abs(a['fill'] - b['fill']) > 0.04 * tolerance:
        return True
    return any(abs(p - q) > 4 * tolerance for p, q in zip(a['color'], b['color']))


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    tolerance = float(sys.argv[sys.argv.index('--tolerance') + 1]) if '--tolerance' in sys.argv else 1.0
    if '--tolerance' in sys.argv:
        args.remove(sys.argv[sys.argv.index('--tolerance') + 1])
    if len(args) == 1:
        boxes = read(args[0])
        for (name, c), b in boxes.items():
            print(f'{name:7} {label(name, c):7} {text(b)}')
        return
    if len(args) != 2:
        sys.exit(__doc__)
    a, b = read(args[0]), read(args[1])
    different = 0
    for key in a:
        if differs(a[key], b[key], tolerance):
            different += 1
            print(f'{key[0]:7} {label(*key)}')
            print(f'   {args[0]}: {text(a[key])}')
            print(f'   {args[1]}: {text(b[key])}')
    print(f'{len(a) - different} of {len(a)} boxes equal within {tolerance} pt')
    sys.exit(1 if different else 0)


main()
