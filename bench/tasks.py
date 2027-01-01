"""The benchmark cases: what an agent is asked to do with its art tool, and what a correct result is.

Each case builds its fixture files in an empty work folder, gives one prompt, and knows the exact result:
pictures to compare pixel by pixel, files that must not change, an exact reply, or the layers of a file.
The expected results are computed here from the rule in the prompt. They are never written to the work folder.

The cases follow what real sessions did with the LibreSprite tool (199 script runs, November 2026): open a
PNG, write pixels by rule or from data, save; recolour; crop; compose; procedural fills on large pictures.
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

import stack
from png import CLEAR, RGBA, Img, difference, read_png, write_png

# --- Colours, grids and a small random generator that gives the same numbers on every machine -------------

PAL = {
    "k": (20, 24, 36), "p": (96, 44, 110), "r": (190, 60, 70), "o": (236, 130, 74),
    "y": (250, 206, 110), "l": (160, 232, 104), "g": (60, 172, 96), "t": (34, 110, 126),
    "n": (44, 58, 120), "b": (64, 98, 206), "c": (70, 170, 240), "w": (240, 240, 236),
}


def op(key: str) -> RGBA:
    r, g, b = PAL[key]
    return (r, g, b, 255)


def hx(key: str) -> str:
    return "#%02x%02x%02x" % PAL[key]


def legend(keys: str) -> str:
    return ", ".join(f"{key} = {hx(key)}" for key in keys)


class Rng:
    def __init__(self, seed: int):
        self.s = (seed * 7919 + 17) & 0x7FFFFFFF or 1

    def below(self, n: int) -> int:
        self.s = (self.s * 1103515245 + 12345) & 0x7FFFFFFF
        return (self.s >> 8) % n

    def chance(self, per_thousand: int) -> bool:
        return self.below(1000) < per_thousand

    def pick(self, items):
        return items[self.below(len(items))]


def grid_img(rows: list[str]) -> Img:
    assert all(len(row) == len(rows[0]) for row in rows), "grid rows differ in length"
    img = Img(len(rows[0]), len(rows))
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            if ch != ".":
                img.px[y][x] = op(ch)
    return img


def random_sprite(rng: Rng, keys: str, size: int = 16, fill: int = 550) -> Img:
    img = Img(size, size)
    for y in range(size):
        for x in range(size):
            if rng.chance(fill):
                img.px[y][x] = op(rng.pick(keys))
    return img


def random_sheet(rng: Rng, cols: int, rows: int, keys: str, cell: int = 16) -> Img:
    img = Img(cols * cell, rows * cell)
    for r in range(rows):
        for c in range(cols):
            img.paste(random_sprite(rng, keys, cell), c * cell, r * cell)
    return img


HEART = [
    "................",
    "..kkk....kkk....",
    ".krrrk..krrrk...",
    "krrwrrkkrrrrrk..",
    "krwrrrrrrrrrrk..",
    "krrrrrrrrrrrrk..",
    "krrrrrrrrrrrrk..",
    ".krrrrrrrrrrk...",
    "..krrrrrrrrk....",
    "...krrrrrrk.....",
    "....krrrrk......",
    ".....krrk.......",
    "......kk........",
    "................",
    "..y..........y..",
    "................",
]
GEM = [
    "................",
    ".......bb.......",
    "......bccb......",
    ".....bcwccb.....",
    "....bcwccccb....",
    "...bcwcccccnb...",
    "..bcccccccccnb..",
    ".bccccccccccnnb.",
    ".bncccccccccnnb.",
    "..bncccccccnnb..",
    "...bncccccnnb...",
    "....bncccnnb....",
    ".....bncnnb.....",
    "......bnnb......",
    ".......bb.......",
    "................",
]

RULES = (
    "Pixel (0, 0) is the top left pixel: x goes right and y goes down. "
    "A colour written as #rrggbb is fully opaque."
)
DONE = "Change no other file. When the work is done, reply with the single word DONE."

JS = r"""const col = app.pixelColor;
const C = function (h) { return col.rgba(parseInt(h.substr(1, 2), 16), parseInt(h.substr(3, 2), 16), parseInt(h.substr(5, 2), 16), 255); };
const T = col.rgba(0, 0, 0, 0);
const same = function (v, h) { return col.rgbaA(v) === 255 && col.rgbaR(v) === parseInt(h.substr(1, 2), 16) && col.rgbaG(v) === parseInt(h.substr(3, 2), 16) && col.rgbaB(v) === parseInt(h.substr(5, 2), 16); };
"""


def q(value) -> str:
    return json.dumps(str(value))


# --- A built case ---------------------------------------------------------------------------------------

@dataclass
class Built:
    prompt: str
    checked: str                                              # one line: what the checker compares
    files: dict[str, Img] = field(default_factory=dict)       # file name -> the exact expected picture
    unchanged: dict[str, Img] = field(default_factory=dict)   # fixture file -> its picture, which must stay
    answer: Callable[[str], str] | None = None                # reply check: returns "" or the problem
    layered: Callable[[Path], list[str]] | None = None        # check of a layered file: returns problems
    oracle: dict[str, list[str]] = field(default_factory=dict)  # stack name -> reference scripts
    oracle_reply: Callable[[list[str]], str] | None = None    # the reply that the reference solution gives
    rules: list = field(default_factory=list)                 # (rule name, check): the check returns "" or the problem
    spoilers: list = field(default_factory=list)              # (rule name, change of a solved folder that breaks the rule)
    engine: dict = field(default_factory=dict)                # rule name -> (file, the same rule for `pixel-engine check`, base files)


@dataclass
class Case:
    id: str
    tags: list[str]
    title: str
    build: Callable[[Path], Built]


def rule_results(built: Built) -> dict[str, str]:
    """Each rule of a case with rules: its name and "" when it holds, else the problem."""
    results = {}
    for name, check in built.rules:
        try:
            results[name] = check()
        except Exception as error:  # A result that the check cannot read breaks the rule.
            results[name] = f"the check did not end: {error}"
    return results


def grade(built: Built, work: Path, reply: str) -> tuple[bool, str]:
    """Compare the work folder and the reply with the expected result. Returns (passed, explanation)."""
    problems = [f"rule \"{name}\": {text}" for name, text in rule_results(built).items() if text]
    for name, want in built.files.items():
        path = work / name
        if not path.is_file():
            problems.append(f"{name} does not exist")
            continue
        try:
            got = read_png(path)
        except Exception as error:  # A file that is not a readable PNG is a wrong result.
            problems.append(f"{name} cannot be read as a PNG: {error}")
            continue
        text = difference(got, want)
        if text:
            problems.append(f"{name}: {text}")
    for name, want in built.unchanged.items():
        path = work / name
        if not path.is_file():
            problems.append(f"{name} is gone")
            continue
        try:
            text = difference(read_png(path), want)
        except Exception as error:
            text = f"cannot be read as a PNG: {error}"
        if text:
            problems.append(f"{name} must not change: {text}")
    if built.layered is not None:
        try:
            problems.extend(built.layered(work))
        except Exception as error:
            problems.append(f"the layered file cannot be read: {error}")
    if built.answer is not None:
        text = built.answer(reply or "")
        if text:
            problems.append(text)
    return (not problems, "; ".join(problems) if problems else "correct")


# --- The cases ------------------------------------------------------------------------------------------

def c01(work: Path) -> Built:
    out = work / "frame.png"
    want = Img(12, 12)
    for i in range(1, 11):
        for x, y in ((i, 0), (i, 11), (0, i), (11, i)):
            want.px[y][x] = op("k")
    for i in range(1, 11):
        want.px[1][i] = op("y")
        want.px[i][1] = op("y")
    for i in range(2, 11):
        want.px[10][i] = op("p")
        want.px[i][10] = op("p")
    for y in range(2, 10):
        for x in range(2, 10):
            want.px[y][x] = op("o")
    want.px[1][1] = op("w")
    want.px[10][10] = op("k")
    prompt = f"""Create a new PNG file at {out}: 12 by 12 pixels, transparent background. {RULES}

Draw these steps in order. A later step replaces the pixels of an earlier step.
1. Ring, colour {hx('k')}: the pixels (x, 0) and (x, 11) for x from 1 to 10, and the pixels (0, y) and (11, y) for y from 1 to 10.
2. Highlight, colour {hx('y')}: the pixels (x, 1) for x from 1 to 10, and the pixels (1, y) for y from 1 to 10.
3. Shadow, colour {hx('p')}: the pixels (x, 10) for x from 2 to 10, and the pixels (10, y) for y from 2 to 10.
4. Inside, colour {hx('o')}: every pixel with x from 2 to 9 and y from 2 to 9.
5. Two single pixels: (1, 1) gets {hx('w')}, and (10, 10) gets {hx('k')}.
The four corner pixels of the picture stay transparent.

{DONE}"""
    script = JS + f"""command.NewFile({{width: 12, height: 12}});
const img = app.activeImage;
for (let i = 1; i <= 10; i++) {{ img.putPixel(i, 0, C('{hx('k')}')); img.putPixel(i, 11, C('{hx('k')}')); img.putPixel(0, i, C('{hx('k')}')); img.putPixel(11, i, C('{hx('k')}')); }}
for (let i = 1; i <= 10; i++) {{ img.putPixel(i, 1, C('{hx('y')}')); img.putPixel(1, i, C('{hx('y')}')); }}
for (let i = 2; i <= 10; i++) {{ img.putPixel(i, 10, C('{hx('p')}')); img.putPixel(10, i, C('{hx('p')}')); }}
for (let y = 2; y <= 9; y++) for (let x = 2; x <= 9; x++) img.putPixel(x, y, C('{hx('o')}'));
img.putPixel(1, 1, C('{hx('w')}')); img.putPixel(10, 10, C('{hx('k')}'));
app.activeSprite.saveAs({q(out)});
"""
    return Built(prompt, "frame.png: all 144 pixels", files={"frame.png": want}, oracle={"libresprite": [script]})


def _grid_script(rows: list[str], keys: str, x0: int, y0: int, target: str) -> str:
    """Script lines that write a grid into `target` (an image variable) at (x0, y0), dots as transparent."""
    table = "{" + ", ".join(f"'{key}': '{hx(key)}'" for key in keys) + "}"
    return (
        f"const rows = {json.dumps(rows)};\nconst key = {table};\n"
        f"for (let y = 0; y < rows.length; y++) for (let x = 0; x < rows[y].length; x++) {{\n"
        f"  const ch = rows[y][x];\n  {target}.putPixel({x0} + x, {y0} + y, ch === '.' ? T : C(key[ch]));\n}}\n"
    )


def c02(work: Path) -> Built:
    out = work / "heart.png"
    prompt = f"""Create a new PNG file at {out}: 16 by 16 pixels. {RULES}

Each character of the grid is one pixel, and the first line is the top row. A dot is a transparent pixel.
Legend: {legend('krwy')}

{chr(10).join(HEART)}

{DONE}"""
    script = JS + "command.NewFile({width: 16, height: 16});\nconst img = app.activeImage;\n" + \
        _grid_script(HEART, "krwy", 0, 0, "img") + f"app.activeSprite.saveAs({q(out)});\n"
    return Built(prompt, "heart.png: all 256 pixels", files={"heart.png": grid_img(HEART)},
                 oracle={"libresprite": [script]})


def c03(work: Path) -> Built:
    sheet = random_sheet(Rng(3), 8, 2, "pty")
    write_png(work / "sheet.png", sheet)
    want = sheet.copy()
    want.paste(grid_img(GEM), 5 * 16, 1 * 16)
    path = work / "sheet.png"
    prompt = f"""The file {path} is a sheet of cells. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0. {RULES}

Replace the cell at column 5, row 1 with the grid below. Replace every pixel of the cell: a dot makes the pixel transparent. Do not change the other cells. Save the result to the same file.
Legend: {legend('bcwn')}

{chr(10).join(GEM)}

{DONE}"""
    script = JS + f"if (!app.open({q(path)})) throw new Error('no sheet');\nconst img = app.activeImage;\n" + \
        _grid_script(GEM, "bcwn", 80, 16, "img") + "app.activeSprite.save();\n"
    return Built(prompt, "sheet.png: the new cell and every other cell", files={"sheet.png": want},
                 oracle={"libresprite": [script]})


def c04(work: Path) -> Built:
    sheet = random_sheet(Rng(4), 8, 2, "kry")
    path = work / "icons.png"
    write_png(path, sheet)
    want = sheet.copy()
    for y in range(16):
        for x in range(32, 48):
            if want.px[y][x] == op("r"):
                want.px[y][x] = op("c")
    assert want.px != sheet.px
    prompt = f"""The file {path} is a sheet of cells. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0. {RULES}

In the cell at column 2, row 0, change every pixel of colour {hx('r')} to colour {hx('c')}. Pixels of that colour in other cells must not change. Save the result to the same file.

{DONE}"""
    script = JS + f"""if (!app.open({q(path)})) throw new Error('no sheet');
const img = app.activeImage;
for (let y = 0; y < 16; y++) for (let x = 32; x < 48; x++) if (same(img.getPixel(x, y), '{hx('r')}')) img.putPixel(x, y, C('{hx('c')}'));
app.activeSprite.save();
"""
    return Built(prompt, "icons.png: the cell and every other cell", files={"icons.png": want},
                 oracle={"libresprite": [script]})


def c05(work: Path) -> Built:
    sheet = random_sheet(Rng(5), 8, 4, "ntwo")
    path = work / "kit.png"
    write_png(path, sheet)
    want = sheet.copy()
    swap = {op("n"): op("k"), op("t"): op("g")}
    for row in want.px:
        for x, p in enumerate(row):
            row[x] = swap.get(p, p)
    prompt = f"""The file {path} is a picture of 128 by 64 pixels. {RULES}

In the whole picture, change every pixel of colour {hx('n')} to colour {hx('k')}, and every pixel of colour {hx('t')} to colour {hx('g')}. Save the result to the same file.

{DONE}"""
    script = JS + f"""if (!app.open({q(path)})) throw new Error('no file');
const img = app.activeImage;
for (let y = 0; y < img.height; y++) for (let x = 0; x < img.width; x++) {{
  const v = img.getPixel(x, y);
  if (same(v, '{hx('n')}')) img.putPixel(x, y, C('{hx('k')}'));
  else if (same(v, '{hx('t')}')) img.putPixel(x, y, C('{hx('g')}'));
}}
app.activeSprite.save();
"""
    return Built(prompt, "kit.png: all 8,192 pixels", files={"kit.png": want}, oracle={"libresprite": [script]})


def c06(work: Path) -> Built:
    sheet = random_sheet(Rng(6), 8, 2, "gly")
    path = work / "tiles.png"
    write_png(path, sheet)
    want = sheet.copy()
    source = sheet.region(16, 16, 16, 16)
    mirror = Img(16, 16)
    for y in range(16):
        mirror.px[y] = list(reversed(source.px[y]))
    want.paste(mirror, 6 * 16, 0)
    prompt = f"""The file {path} is a sheet of cells. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0. {RULES}

Copy the cell at column 1, row 1 into the cell at column 6, row 0, mirrored left to right: the left column of the source becomes the right column of the copy. Replace every pixel of the target cell. The source cell and the other cells do not change. Save the result to the same file.

{DONE}"""
    script = JS + f"""if (!app.open({q(path)})) throw new Error('no sheet');
const img = app.activeImage;
const src = [];
for (let y = 0; y < 16; y++) {{ src.push([]); for (let x = 0; x < 16; x++) src[y].push(img.getPixel(16 + x, 16 + y)); }}
for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) img.putPixel(96 + x, y, src[y][15 - x]);
app.activeSprite.save();
"""
    return Built(prompt, "tiles.png: the mirrored cell and every other cell", files={"tiles.png": want},
                 oracle={"libresprite": [script]})


def c07(work: Path) -> Built:
    rng = Rng(7)
    shape = Img(16, 16)
    for (x0, y0, x1, y1, key) in ((4, 3, 9, 8, "y"), (7, 6, 12, 12, "o"), (0, 10, 3, 13, "y")):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                shape.px[y][x] = op(key)
    for _ in range(6):  # A few holes, so that the rule also acts inside the shape.
        shape.px[4 + rng.below(8)][5 + rng.below(7)] = CLEAR
    path = work / "shape.png"
    write_png(path, shape)
    want = shape.copy()
    for y in range(16):
        for x in range(16):
            if shape.px[y][x][3] != 0:
                continue
            near = ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1))
            if any(0 <= a < 16 and 0 <= b < 16 and shape.px[b][a][3] != 0 for a, b in near):
                want.px[y][x] = op("k")
    prompt = f"""The file {path} is a picture of 16 by 16 pixels. Each pixel is fully opaque or fully transparent. {RULES}

Add an outline of colour {hx('k')}. The rule: a transparent pixel becomes {hx('k')} when the pixel directly left, right, above or below it is opaque in the picture as it is now. Positions outside the picture do not count. Opaque pixels do not change. Save the result to the same file.

{DONE}"""
    script = JS + f"""if (!app.open({q(path)})) throw new Error('no file');
const img = app.activeImage;
const solid = function (x, y) {{ return x >= 0 && y >= 0 && x < 16 && y < 16 && col.rgbaA(img.getPixel(x, y)) !== 0; }};
const add = [];
for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++)
  if (!solid(x, y) && (solid(x - 1, y) || solid(x + 1, y) || solid(x, y - 1) || solid(x, y + 1))) add.push([x, y]);
for (const p of add) img.putPixel(p[0], p[1], C('{hx('k')}'));
app.activeSprite.save();
"""
    return Built(prompt, "shape.png: all 256 pixels", files={"shape.png": want}, oracle={"libresprite": [script]})


def c08(work: Path) -> Built:
    rng = Rng(8)
    keys = "krygbw"
    clean = random_sprite(rng, keys, 16, 700)
    noisy = clean.copy()
    for y in range(16):
        for x in range(16):
            p = noisy.px[y][x]
            if p[3]:
                noisy.px[y][x] = tuple(max(0, min(255, p[i] + rng.below(13) - 6)) for i in range(3)) + (255,)
    path = work / "noisy.png"
    write_png(path, noisy)
    assert noisy.px != clean.px
    prompt = f"""The file {path} is a picture of 16 by 16 pixels. Its colours are a little off. {RULES}

Give each pixel that is not transparent the nearest colour of this palette: {', '.join(hx(key) for key in keys)}. The nearest colour is the one with the smallest sum of the squares of the differences in red, green and blue. Transparent pixels stay transparent. Save the result to the same file.

{DONE}"""
    script = JS + f"""if (!app.open({q(path)})) throw new Error('no file');
const img = app.activeImage;
const pal = {json.dumps([list(PAL[key]) for key in keys])};
for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) {{
  const v = img.getPixel(x, y);
  if (col.rgbaA(v) === 0) continue;
  let best = 0, bestD = 1e9;
  for (let i = 0; i < pal.length; i++) {{
    const d = Math.pow(col.rgbaR(v) - pal[i][0], 2) + Math.pow(col.rgbaG(v) - pal[i][1], 2) + Math.pow(col.rgbaB(v) - pal[i][2], 2);
    if (d < bestD) {{ bestD = d; best = i; }}
  }}
  img.putPixel(x, y, col.rgba(pal[best][0], pal[best][1], pal[best][2], 255));
}}
app.activeSprite.save();
"""
    return Built(prompt, "noisy.png: all 256 pixels", files={"noisy.png": clean}, oracle={"libresprite": [script]})


def c09(work: Path) -> Built:
    sheet = random_sheet(Rng(9), 8, 4, "nbcw")
    path, out = work / "atlas.png", work / "part.png"
    write_png(path, sheet)
    prompt = f"""The file {path} is a picture of 128 by 64 pixels. {RULES}

Save a part of it as a new PNG file at {out}: the rectangle whose top left pixel is (40, 8), 48 pixels wide and 32 pixels high. Do not change {path.name}.

{DONE}"""
    script = JS + f"""if (!app.open({q(path)})) throw new Error('no file');
const src = app.activeImage;
const part = [];
for (let y = 0; y < 32; y++) {{ part.push([]); for (let x = 0; x < 48; x++) part[y].push(src.getPixel(40 + x, 8 + y)); }}
command.NewFile({{width: 48, height: 32}});
const img = app.activeImage;
for (let y = 0; y < 32; y++) for (let x = 0; x < 48; x++) img.putPixel(x, y, part[y][x]);
app.activeSprite.saveAs({q(out)});
"""
    return Built(prompt, "part.png: all 1,536 pixels; atlas.png must not change",
                 files={"part.png": sheet.region(40, 8, 48, 32)}, unchanged={"atlas.png": sheet},
                 oracle={"libresprite": [script]})


def c10(work: Path) -> Built:
    small = random_sprite(Rng(10), "rkyw", 16, 600)
    path, out = work / "icon.png", work / "icon-6x.png"
    write_png(path, small)
    want = Img(96, 96)
    for y in range(96):
        for x in range(96):
            want.px[y][x] = small.px[y // 6][x // 6]
    prompt = f"""The file {path} is a picture of 16 by 16 pixels. {RULES}

Create an enlarged copy at {out}: 96 by 96 pixels, with hard pixels. Each pixel of the source becomes a block of 6 by 6 pixels with the same colour. Do not change {path.name}.

{DONE}"""
    script = JS + f"""if (!app.open({q(path)})) throw new Error('no file');
const src = app.activeImage;
const px = [];
for (let y = 0; y < 16; y++) {{ px.push([]); for (let x = 0; x < 16; x++) px[y].push(src.getPixel(x, y)); }}
command.NewFile({{width: 96, height: 96}});
const img = app.activeImage;
for (let y = 0; y < 96; y++) for (let x = 0; x < 96; x++) img.putPixel(x, y, px[Math.floor(y / 6)][Math.floor(x / 6)]);
app.activeSprite.saveAs({q(out)});
"""
    return Built(prompt, "icon-6x.png: all 9,216 pixels; icon.png must not change",
                 files={"icon-6x.png": want}, unchanged={"icon.png": small}, oracle={"libresprite": [script]})


def c11(work: Path) -> Built:
    rng = Rng(11)
    frames = [random_sprite(rng, "tgyk", 16, 500) for _ in range(4)]
    names = [f"walk_{i}.png" for i in range(4)]
    for name, img in zip(names, frames):
        write_png(work / name, img)
    out = work / "walk-sheet.png"
    want = Img(64, 16)
    for i, img in enumerate(frames):
        want.paste(img, i * 16, 0)
    prompt = f"""The folder {work} has four pictures of 16 by 16 pixels: {', '.join(names)}. {RULES}

Create a sheet at {out}: 64 by 16 pixels, with the four pictures side by side. walk_0 is at the left, then walk_1, walk_2 and walk_3. Do not change the four pictures.

{DONE}"""
    script = JS + f"""const frames = [];
for (let i = 0; i < 4; i++) {{
  if (!app.open({q(work)} + '/walk_' + i + '.png')) throw new Error('no frame ' + i);
  const src = app.activeImage, px = [];
  for (let y = 0; y < 16; y++) {{ px.push([]); for (let x = 0; x < 16; x++) px[y].push(src.getPixel(x, y)); }}
  frames.push(px);
}}
command.NewFile({{width: 64, height: 16}});
const img = app.activeImage;
for (let i = 0; i < 4; i++) for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) img.putPixel(i * 16 + x, y, frames[i][y][x]);
app.activeSprite.saveAs({q(out)});
"""
    return Built(prompt, "walk-sheet.png: all 1,024 pixels; the four frames must not change",
                 files={"walk-sheet.png": want}, unchanged=dict(zip(names, frames)), oracle={"libresprite": [script]})


BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]


def c12(work: Path) -> Built:
    out = work / "gradient.png"
    want = Img(256, 128)
    for y in range(128):
        for x in range(256):
            # t > b  <=>  x / 255 > (m + 0.5) / 16  <=>  32 x > 255 (2 m + 1). No pixel has equality.
            want.px[y][x] = op("y") if 32 * x > 255 * (2 * BAYER[y % 4][x % 4] + 1) else op("n")
    prompt = f"""Create a new PNG file at {out}: 256 by 128 pixels, every pixel opaque. It is a dithered gradient from colour {hx('n')} at the left to colour {hx('y')} at the right. {RULES}

For each pixel (x, y):
- t = x / 255
- b = (M[y mod 4][x mod 4] + 0.5) / 16, with the matrix M = {json.dumps(BAYER)} (M[row][column])
- the pixel has colour {hx('y')} when t > b, else colour {hx('n')}

{DONE}"""
    script = JS + f"""const M = {json.dumps(BAYER)};
const A = {json.dumps(list(PAL['n']))}, B = {json.dumps(list(PAL['y']))};
command.NewFile({{width: 256, height: 128}});
const d = new Uint8Array(256 * 128 * 4);
for (let y = 0; y < 128; y++) for (let x = 0; x < 256; x++) {{
  const c = (x / 255 > (M[y % 4][x % 4] + 0.5) / 16) ? B : A, i = (y * 256 + x) * 4;
  d[i] = c[0]; d[i + 1] = c[1]; d[i + 2] = c[2]; d[i + 3] = 255;
}}
app.activeImage.putImageData(d);
app.activeSprite.saveAs({q(out)});
"""
    return Built(prompt, "gradient.png: all 32,768 pixels", files={"gradient.png": want},
                 oracle={"libresprite": [script]})


def c13(work: Path) -> Built:
    canvas = Img(630, 500)
    for y in range(500):
        row = canvas.px[y]
        for x in range(630):
            row[x] = op("n") if ((x // 30) + (y // 25)) % 2 == 0 else op("t")
    path = work / "cover.png"
    write_png(path, canvas)
    want = canvas.copy()
    for y in range(500):
        for x in range(630):
            if (x - 315) ** 2 * 14400 + (y - 250) ** 2 * 40000 <= 576000000:
                want.px[y][x] = op("o")
    prompt = f"""The file {path} is a picture of 630 by 500 pixels. {RULES}

Draw a filled ellipse of colour {hx('o')}. A pixel (x, y) is in the ellipse when
(x - 315)^2 * 14400 + (y - 250)^2 * 40000 <= 576000000.
Every pixel in the ellipse gets that colour. The other pixels do not change. Save the result to the same file.

{DONE}"""
    script = JS + f"""if (!app.open({q(path)})) throw new Error('no file');
const img = app.activeImage, d = img.getImageData(), c = {json.dumps(list(PAL['o']))};
for (let y = 0; y < 500; y++) for (let x = 0; x < 630; x++)
  if ((x - 315) * (x - 315) * 14400 + (y - 250) * (y - 250) * 40000 <= 576000000) {{
    const i = (y * 630 + x) * 4; d[i] = c[0]; d[i + 1] = c[1]; d[i + 2] = c[2]; d[i + 3] = 255;
  }}
img.putImageData(d);
app.activeSprite.save();
"""
    return Built(prompt, "cover.png: all 315,000 pixels", files={"cover.png": want}, oracle={"libresprite": [script]})


def _first_integer(reply: str) -> int | None:
    found = re.search(r"-?\d[\d,]*", reply)
    return int(found.group(0).replace(",", "")) if found else None


def c14(work: Path) -> Built:
    rng = Rng(14)
    a = random_sheet(rng, 8, 2, "kryopwg")
    b = random_sheet(rng, 8, 3, "pwgtnb", cell=24)
    extra = [(201, 77, 13), (13, 201, 77), (77, 13, 201), (128, 128, 0)]
    for i, colour in enumerate(extra):  # Four more colours in the second file.
        for j in range(5):
            b.px[3 + i * 9][7 + j * 31] = colour + (255,)
    for i in range(30):  # Pixels that are not fully opaque: their colours do not count.
        a.px[rng.below(32)][rng.below(128)] = (9, 99, 199 - i, 128)
    write_png(work / "icons-a.png", a)
    write_png(work / "icons-b.png", b)
    inks = {p[:3] for img in (a, b) for row in img.px for p in row if p[3] == 255}
    count = len(inks)
    prompt = f"""The files {work / 'icons-a.png'} and {work / 'icons-b.png'} are two sheets of icons.

How many different colours do the two files use together? Count only the pixels that are fully opaque (alpha 255). Two pixels have the same colour when their red, green and blue values are equal. Change no file.

Reply with the number only."""

    def answer(reply: str) -> str:
        got = _first_integer(reply)
        if got is None:
            return "the reply has no number"
        return "" if got == count else f"the reply says {got}, and the number is {count}"

    script = JS + f"""const seen = {{}};
for (const name of ['icons-a.png', 'icons-b.png']) {{
  if (!app.open({q(work)} + '/' + name)) throw new Error('no ' + name);
  const img = app.activeImage;
  for (let y = 0; y < img.height; y++) for (let x = 0; x < img.width; x++) {{
    const v = img.getPixel(x, y);
    if (col.rgbaA(v) === 255) seen[col.rgbaR(v) + ',' + col.rgbaG(v) + ',' + col.rgbaB(v)] = 1;
  }}
}}
console.log(Object.keys(seen).length);
"""
    return Built(prompt, f"the reply: the number {count}; the two files must not change",
                 unchanged={"icons-a.png": a, "icons-b.png": b}, answer=answer,
                 oracle={"libresprite": [script]}, oracle_reply=lambda texts: texts[-1])


def c15(work: Path) -> Built:
    sheet = random_sheet(Rng(15), 8, 2, "kry")
    path = work / "glyphs.png"
    write_png(path, sheet)
    letter = {op(key): key for key in "kry"}
    cell = sheet.region(3 * 16, 1 * 16, 16, 16)
    lines = ["".join(letter.get(p, ".") for p in row) for row in cell.px]
    prompt = f"""The file {path} is a sheet of cells. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0.

Report the cell at column 3, row 1 as text: 16 lines of 16 characters, the top row first. Write a dot for a transparent pixel, and these letters for the colours: {legend('kry')}. Change no file.

Reply with the 16 lines only."""

    def answer(reply: str) -> str:
        rows = [line.strip().strip("`") for line in reply.splitlines()]
        rows = [row for row in rows if re.fullmatch(r"[.kry]{16}", row)]
        if len(rows) != 16:
            return f"the reply has {len(rows)} lines of 16 grid characters, not 16"
        wrong = sum(1 for got, want in zip(rows, lines) for g, w in zip(got, want) if g != w)
        return "" if wrong == 0 else f"{wrong} of 256 characters of the reply are wrong"

    script = JS + f"""if (!app.open({q(path)})) throw new Error('no sheet');
const img = app.activeImage, key = {{}};
key[C('{hx('k')}')] = 'k'; key[C('{hx('r')}')] = 'r'; key[C('{hx('y')}')] = 'y';
for (let y = 0; y < 16; y++) {{
  let line = '';
  for (let x = 0; x < 16; x++) {{ const v = img.getPixel(48 + x, 16 + y); line += col.rgbaA(v) === 0 ? '.' : key[v]; }}
  console.log(line);
}}
"""
    return Built(prompt, "the reply: 16 lines, all 256 characters; the file must not change",
                 unchanged={"glyphs.png": sheet}, answer=answer,
                 oracle={"libresprite": [script]}, oracle_reply=lambda texts: texts[-1])


def _over(top: Img, bottom: Img) -> Img:
    out = bottom.copy()
    for y in range(top.h):
        for x in range(top.w):
            if top.px[y][x][3]:
                out.px[y][x] = top.px[y][x]
    return out


def _layer_problems(path: Path, want: list[tuple[str, Img, bool]]) -> list[str]:
    """Compare a layered file with the expected layers: (name, picture, visible), bottom layer first."""
    if not path.is_file():
        return [f"{path.name} does not exist"]
    got = stack.read_layers(path)
    problems = []
    names = [layer["name"] for layer in got["layers"]]
    if names != [name for name, _, _ in want]:
        return [f"{path.name}: the layers are {names} from bottom to top, expected {[name for name, _, _ in want]}"]
    for layer, (name, img, visible) in zip(got["layers"], want):
        if layer["visible"] != visible:
            problems.append(f"{path.name}: layer {name} is {'visible' if layer['visible'] else 'hidden'}")
        text = difference(layer["img"], img)
        if text:
            problems.append(f"{path.name}: layer {name}: {text}")
    return problems


def c16(work: Path) -> Built:
    ase, flat = work / "badge.ase", work / "badge.png"
    fill_rows = [re.sub(r"[ky]", ".", row) for row in HEART]
    ink_rows = [re.sub(r"[rw]", ".", row) for row in HEART]
    fill, ink = grid_img(fill_rows), grid_img(ink_rows)
    prompt = f"""Create a layered sprite file at {ase} (the .ase format of Aseprite and LibreSprite): 16 by 16 pixels, RGB colour, one frame, with exactly two layers. {RULES}

The bottom layer has the name fill and holds grid A. The top layer has the name ink and holds grid B. Each character of a grid is one pixel, and the first line is the top row. A dot is a transparent pixel.
Legend: {legend('krwy')}

Grid A (layer fill):
{chr(10).join(fill_rows)}

Grid B (layer ink):
{chr(10).join(ink_rows)}

Also save a flat PNG copy that shows both layers at {flat}.

{DONE}"""
    # Each grid is written inside its own block, so the two sets of names do not meet.
    script = (
        JS + "command.NewFile({width: 16, height: 16});\nconst s = app.activeSprite;\ns.layer(0).name = 'fill';\n"
        + "{ const img = app.activeImage;\n" + _grid_script(fill_rows, "rw", 0, 0, "img") + "}\n"
        + "command.NewLayer({name: 'ink'});\ns.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);\n"
        + "{ const img = app.activeImage;\n" + _grid_script(ink_rows, "ky", 0, 0, "img") + "}\n"
        + f"s.saveAs({q(ase)});\ns.saveAs({q(flat)}, true);\n"
    )
    return Built(prompt, "badge.ase: two layers by name, each layer's 256 pixels; badge.png: all 256 pixels",
                 files={"badge.png": _over(ink, fill)},
                 layered=lambda w: _layer_problems(w / "badge.ase", [("fill", fill, True), ("ink", ink, True)]),
                 oracle={"libresprite": [script]})


def c17(work: Path) -> Built:
    ase, flat = work / "emblem.ase", work / "emblem.png"
    fill = grid_img([re.sub(r"b", ".", row) for row in GEM])
    ink = grid_img([re.sub(r"[cwn]", ".", row) for row in GEM])
    guide = Img(16, 16)
    for y in range(16):
        for x in range(16):
            if x % 4 == 0 or y % 4 == 0:
                guide.px[y][x] = op("l")
    stack.write_layers(ase, 16, 16, [("fill", fill, True), ("ink", ink, True), ("guide", guide, True)])
    ink_after = ink.copy()
    for row in ink_after.px:
        for x, p in enumerate(row):
            if p == op("b"):
                row[x] = op("k")
    prompt = f"""The file {ase} is a layered sprite (the .ase format of Aseprite and LibreSprite): 16 by 16 pixels, with the layers fill, ink and guide from bottom to top. {RULES}

1. On the layer ink, change every pixel of colour {hx('b')} to colour {hx('k')}.
2. Hide the layer guide. Do not delete it, and do not change its pixels.
3. Do not change the layer fill.
Save the result to the same file. Then save a flat PNG copy of the visible layers at {flat}.

{DONE}"""
    script = JS + f"""if (!app.open({q(ase)})) throw new Error('no file');
const s = app.activeSprite;
for (let i = 0; i < s.layerCount; i++) {{
  const L = s.layer(i);
  if (L.name === 'guide') L.isVisible = false;
  if (L.name === 'ink') {{
    const im = L.cel(0).image;
    for (let y = 0; y < im.height; y++) for (let x = 0; x < im.width; x++) if (same(im.getPixel(x, y), '{hx('b')}')) im.putPixel(x, y, C('{hx('k')}'));
  }}
}}
s.save();
s.saveAs({q(flat)}, true);
"""
    return Built(prompt, "emblem.ase: three layers by name, pixels and visibility; emblem.png: all 256 pixels",
                 files={"emblem.png": _over(ink_after, fill)},
                 layered=lambda w: _layer_problems(
                     w / "emblem.ase", [("fill", fill, True), ("ink", ink_after, True), ("guide", guide, False)]),
                 oracle={"libresprite": [script]})


def c18(work: Path) -> Built:
    rng = Rng(18)
    sheet = random_sheet(rng, 8, 2, "bcwk")
    for y in range(32):
        for x in range(128):
            if rng.chance(120):
                r, g, b = PAL[rng.pick("bcwk")]
                sheet.px[y][x] = (r, g, b, rng.pick((64, 128, 200)))
    path = work / "sprites.png"
    write_png(path, sheet)
    want = sheet.copy()
    changed = 0
    for y in range(16):
        for x in range(64, 80):
            if want.px[y][x][3] != 255 and want.px[y][x][3] != 0:
                want.px[y][x] = CLEAR
                changed += 1
    assert changed > 5
    prompt = f"""The file {path} is a sheet of cells. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0. Some pixels are partly transparent (alpha between 1 and 254).

In the cell at column 4, row 0, make every partly transparent pixel fully transparent. Fully opaque pixels do not change. The other cells do not change: they keep their partly transparent pixels. Save the result to the same file.

{DONE}"""
    script = JS + f"""if (!app.open({q(path)})) throw new Error('no sheet');
const img = app.activeImage;
for (let y = 0; y < 16; y++) for (let x = 64; x < 80; x++) if (col.rgbaA(img.getPixel(x, y)) < 255) img.putPixel(x, y, T);
app.activeSprite.save();
"""
    return Built(prompt, "sprites.png: the cell and every other cell, alpha included", files={"sprites.png": want},
                 oracle={"libresprite": [script]})


CASES = [
    Case("c01_piece_frame", ["draw", "small"], "Draw a 12x12 bevelled frame from five numbered steps", c01),
    Case("c02_icon_grid", ["draw", "small"], "Draw a 16x16 icon from a text grid", c02),
    Case("c03_cell_blit", ["edit", "sheet"], "Replace one cell of an 8x2 sheet with a grid", c03),
    Case("c04_cell_recolour", ["edit", "sheet"], "Change one colour inside one cell only", c04),
    Case("c05_sheet_recolour", ["edit", "sheet"], "Change two colours in a whole 128x64 picture", c05),
    Case("c06_cell_mirror", ["edit", "sheet"], "Copy a cell into another cell, mirrored", c06),
    Case("c07_outline", ["edit", "small"], "Add a one-pixel outline by a neighbour rule", c07),
    Case("c08_palette_snap", ["edit", "small"], "Give each pixel the nearest palette colour", c08),
    Case("c09_crop_region", ["files", "sheet"], "Save a rectangle of a picture as a new file", c09),
    Case("c10_enlarge", ["files", "small"], "Make a 6x copy with hard pixels", c10),
    Case("c11_frames_to_sheet", ["files", "sheet"], "Put four pictures side by side in one sheet", c11),
    Case("c12_dither", ["draw", "large"], "Draw a 256x128 dithered gradient from a formula", c12),
    Case("c13_ellipse", ["draw", "large"], "Fill an ellipse on a 630x500 picture", c13),
    Case("c14_ink_count", ["read", "sheet"], "Count the colours of two sheets", c14),
    Case("c15_grid_report", ["read", "sheet"], "Report one cell as a text grid", c15),
    Case("c16_layers_new", ["layers", "small"], "Create a layered file with two named layers", c16),
    Case("c17_layers_edit", ["layers", "small"], "Edit one layer of a layered file and hide another", c17),
    Case("c18_alpha_cleanup", ["edit", "sheet"], "Clear partly transparent pixels in one cell", c18),
]
BY_ID = {case.id: case for case in CASES}
