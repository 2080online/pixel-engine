"""Cases with rules, not pixels: the agent chooses the pixels, and each rule of the prompt is checked.

A case of `tasks.py` gives every pixel, so one picture is correct. A case here gives rules, so many pictures
are correct. The checker gives pass or fail for each rule by name. It gives no mark for how good the picture
looks: that stays a person's judgement and is not part of the benchmark.

Each case has a reference solution (a picture that keeps all rules, written through the stack's own tool) and
one spoiled result for each rule. `selftest.py` proves that the solution passes, that no work fails, and that
each spoiled result fails the rule that it breaks.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Callable

import stack
from png import CLEAR, RGBA, Img, read_png, same_pixel, write_png
from tasks import DONE, GEM, HEART, JS, PAL, RULES, Built, Case, Rng, grid_img, hx, op, q, random_sprite

Rect = tuple[int, int, int, int]  # x, y, width, height
Check = Callable[[], str]         # "" when the rule holds, else the problem in words


# --- Small questions about a picture --------------------------------------------------------------------

def cells(rect: Rect):
    x0, y0, w, h = rect
    return ((x, y) for y in range(y0, y0 + h) for x in range(x0, x0 + w))


def whole(img: Img) -> Rect:
    return (0, 0, img.w, img.h)


def ink(img: Img, rect: Rect) -> list[tuple[int, int]]:
    """The pixels of the rectangle that are not fully transparent."""
    return [(x, y) for x, y in cells(rect) if img.px[y][x][3] != 0]


def colours(img: Img, rect: Rect) -> set[RGBA]:
    return {img.px[y][x] for x, y in ink(img, rect)}


def is_ink(img: Img, x: int, y: int) -> bool:
    return 0 <= x < img.w and 0 <= y < img.h and img.px[y][x][3] != 0


def shapes(points: list[tuple[int, int]]) -> int:
    """The number of groups of pixels that touch by a side or a corner."""
    left, groups = set(points), 0
    while left:
        groups += 1
        stack_ = [left.pop()]
        while stack_:
            x, y = stack_.pop()
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    if (x + dx, y + dy) in left:
                        left.remove((x + dx, y + dy))
                        stack_.append((x + dx, y + dy))
    return groups


def name_of(colour: RGBA) -> str:
    return "#%02x%02x%02x" % colour[:3] + ("" if colour[3] == 255 else f" with alpha {colour[3]}")


def at(points) -> str:
    points = list(points)
    return ", ".join(f"({x},{y})" for x, y in points[:3]) + (f" and {len(points) - 3} more" if len(points) > 3 else "")


# --- Rules that more than one case uses -----------------------------------------------------------------

def rule_size(img: Img, width: int, height: int) -> str:
    return "" if (img.w, img.h) == (width, height) else f"the size is {img.w}x{img.h}, not {width}x{height}"


def rule_hard_alpha(img: Img, rect: Rect) -> str:
    bad = [(x, y) for x, y in cells(rect) if img.px[y][x][3] not in (0, 255)]
    return f"partly transparent pixels at {at(bad)}" if bad else ""


def rule_only(img: Img, rect: Rect, allowed: set[RGBA]) -> str:
    bad = [(x, y) for x, y in ink(img, rect) if img.px[y][x] not in allowed]
    return f"{name_of(img.px[bad[0][1]][bad[0][0]])} is not a permitted colour, at {at(bad)}" if bad else ""


def rule_count(img: Img, rect: Rect, low: int, high: int) -> str:
    n = len(colours(img, rect))
    return "" if low <= n <= high else f"{n} colours, not {low} to {high}"


def rule_unchanged(img: Img, base: Img, free: list[Rect]) -> str:
    if (img.w, img.h) != (base.w, base.h):
        return f"the size is {img.w}x{img.h}, not {base.w}x{base.h}"
    open_ = {p for rect in free for p in cells(rect)}
    bad = [(x, y) for x, y in cells(whole(base)) if (x, y) not in open_ and not same_pixel(img.px[y][x], base.px[y][x])]
    return f"{len(bad)} pixels changed outside the permitted area, at {at(bad)}" if bad else ""


def rule_at_least(img: Img, rect: Rect, n: int) -> str:
    got = len(ink(img, rect))
    return "" if got >= n else f"{got} pixels with colour, fewer than {n}"


def rule_one_shape(img: Img, rect: Rect) -> str:
    n = shapes(ink(img, rect))
    return "" if n == 1 else f"{n} separate shapes, not 1"


def rule_outline(img: Img, rect: Rect, line: RGBA) -> str:
    """Each coloured pixel beside a transparent pixel (or beside the edge of the rectangle) has the line colour."""
    x0, y0, w, h = rect

    def inside_ink(x, y):
        return x0 <= x < x0 + w and y0 <= y < y0 + h and img.px[y][x][3] != 0

    bad = [(x, y) for x, y in ink(img, rect)
           if img.px[y][x] != line and not all(inside_ink(x + dx, y + dy) for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)))]
    return f"{len(bad)} edge pixels do not have the colour {name_of(line)}, at {at(bad)}" if bad else ""


def rule_mirror(img: Img, rect: Rect) -> str:
    x0, y0, w, h = rect
    bad = [(x, y) for x, y in cells(rect) if not same_pixel(img.px[y][x], img.px[y][x0 + w - 1 - (x - x0)])]
    return f"{len(bad)} pixels differ from their mirror pixel, at {at(bad)}" if bad else ""


def with_png(work: Path, name: str, rule: Callable[[Img], str]) -> Check:
    """A rule about one PNG file. A file that is missing or not a PNG breaks every rule about it."""
    def check() -> str:
        path = work / name
        if not path.is_file():
            return f"{name} does not exist"
        try:
            img = read_png(path)
        except Exception as error:
            return f"{name} cannot be read as a PNG: {error}"
        return rule(img)
    return check


def guarded(rule: Callable[[Img], str], width: int, height: int) -> Callable[[Img], str]:
    """A rule that reads fixed places needs the right size first."""
    return lambda img: rule_size(img, width, height) or rule(img)


# --- Reference solutions --------------------------------------------------------------------------------

def paint_lines(img: Img, target: str) -> str:
    """Script lines that give each pixel of `target` (an image variable) the pixel of `img`."""
    key, rows = {}, []
    for row in img.px:
        rows.append([key.setdefault(p, len(key)) for p in row])
    table = [list(p) for p in key]
    return (
        f"{{ const table = {json.dumps(table)};\n  const rows = {json.dumps(rows)};\n"
        f"  for (let y = 0; y < rows.length; y++) for (let x = 0; x < rows[y].length; x++) {{\n"
        f"    const c = table[rows[y][x]];\n    {target}.putPixel(x, y, col.rgba(c[0], c[1], c[2], c[3]));\n  }}\n}}\n"
    )


def new_png_script(img: Img, out: Path) -> str:
    return (JS + f"command.NewFile({{width: {img.w}, height: {img.h}}});\n" + paint_lines(img, "app.activeImage")
            + f"app.activeSprite.saveAs({q(out)});\n")


def edit_png_script(img: Img, path: Path) -> str:
    return (JS + f"if (!app.open({q(path)})) throw new Error('the file did not open');\n"
            + paint_lines(img, "app.activeImage") + "app.activeSprite.save();\n")


def disc(img: Img, cx: float, cy: float, radius: float, line: RGBA, fill: RGBA) -> None:
    """A filled disc with a one-pixel line: a pixel of the disc that has a neighbour outside it gets the line."""
    inside = {(x, y) for y in range(img.h) for x in range(img.w) if (x - cx) ** 2 + (y - cy) ** 2 <= radius ** 2}
    for x, y in inside:
        edge = any((x + dx, y + dy) not in inside for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)))
        img.px[y][x] = line if edge else fill


def change(work: Path, name: str, edit: Callable[[Img], None]) -> None:
    img = read_png(work / name)
    edit(img)
    write_png(work / name, img)


def resize(work: Path, name: str) -> None:
    img = read_png(work / name)
    bigger = Img(img.w + 1, img.h)
    bigger.paste(img, 0, 0)
    write_png(work / name, bigger)


# --- r01: a new icon in an empty cell -------------------------------------------------------------------

def r01(work: Path) -> Built:
    sheet = Img(128, 32)
    for row in range(2):
        for column in range(8):
            if (column, row) != (3, 1):
                sheet.paste(grid_img(HEART if (column + row) % 2 == 0 else GEM), column * 16, row * 16)
    path = work / "icons.png"
    write_png(path, sheet)
    cell: Rect = (48, 16, 16, 16)
    inner: Rect = (49, 17, 14, 14)
    present = colours(sheet, whole(sheet))
    line = op("k")
    prompt = f"""The file {path} is a sheet of icons. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0. The cell at column 3, row 1 is empty.

Draw an icon of a key in that cell. You choose the pixels. The icon must keep these rules:
1. No other cell changes.
2. Each pixel of the cell is fully opaque or fully transparent.
3. The icon uses only colours that the sheet has now.
4. The icon has 3, 4 or 5 colours.
5. The icon has at least 60 coloured pixels.
6. The outer ring of the cell stays transparent: the icon is inside the 14 by 14 pixels in the middle of the cell.
7. The icon is one shape: each coloured pixel touches another by a side or a corner, and no part is separate.
8. Each coloured pixel that has a transparent pixel on its left, right, upper or lower side has the colour {hx('k')}.

Save the result to the same file.

{DONE}"""
    want = sheet.copy()
    icon = Img(16, 16)
    disc(icon, 7.5, 7.5, 6, line, op("r"))
    for y in range(4, 8):
        for x in range(4, 8):
            if icon.px[y][x] == op("r"):
                icon.px[y][x] = op("y")
    want.paste(icon, 48, 16)
    png = lambda rule: with_png(work, "icons.png", guarded(rule, 128, 32))  # noqa: E731
    rules = [
        ("other cells unchanged", with_png(work, "icons.png", lambda img: rule_unchanged(img, sheet, [cell]))),
        ("hard alpha", png(lambda img: rule_hard_alpha(img, cell))),
        ("colours of the sheet", png(lambda img: rule_only(img, cell, present))),
        ("3 to 5 colours", png(lambda img: rule_count(img, cell, 3, 5))),
        ("60 pixels", png(lambda img: rule_at_least(img, cell, 60))),
        ("clear ring", png(lambda img: "" if len(ink(img, cell)) == len(ink(img, inner)) else "the outer ring of the cell has coloured pixels")),
        ("one shape", png(lambda img: rule_one_shape(img, cell))),
        ("outline colour", png(lambda img: rule_outline(img, cell, line))),
    ]

    def set_px(x, y, colour):
        return lambda w: change(w, "icons.png", lambda img: img.px[y].__setitem__(x, colour))

    def few(w):
        def edit(img):
            for x, y in cells(cell):
                if img.px[y][x] == op("y"):
                    img.px[y][x] = op("r")
        change(w, "icons.png", edit)

    def small(w):
        def edit(img):
            for x, y in cells(cell):
                if y >= 22:
                    img.px[y][x] = CLEAR
            for x in range(50, 62):
                if img.px[21][x][3]:
                    img.px[21][x] = line
        change(w, "icons.png", edit)

    spoilers = [
        ("other cells unchanged", set_px(5, 5, op("b"))),
        ("hard alpha", set_px(56, 24, (190, 60, 70, 128))),
        ("colours of the sheet", set_px(56, 24, (1, 2, 3, 255))),
        ("3 to 5 colours", few),
        ("60 pixels", small),
        ("clear ring", set_px(48, 24, line)),
        ("one shape", set_px(50, 18, line)),
        ("outline colour", set_px(50, 24, op("r"))),
    ]
    area_json = {"cell": [3, 1], "size": [16, 16]}
    engine = {
        "other cells unchanged": ("icons.png", {"rule": "unchanged", "base": "base.png", "except": [area_json]}, {"base.png": sheet}),
        "hard alpha": ("icons.png", {"rule": "alpha", "area": area_json}, {}),
        "colours of the sheet": ("icons.png", {"rule": "colours", "from": "base.png", "area": area_json}, {"base.png": sheet}),
        "3 to 5 colours": ("icons.png", {"rule": "colours", "min": 3, "max": 5, "area": area_json}, {}),
    }
    return Built(prompt, "icons.png: 8 rules for the new icon; every other cell",
                 rules=rules, spoilers=spoilers, engine=engine, oracle={"libresprite": [edit_png_script(want, path)]})


# --- r02: a hat on a figure -----------------------------------------------------------------------------

def r02(work: Path) -> Built:
    figure = Img(16, 24)
    for y in range(8, 14):
        for x in range(5, 11):
            figure.px[y][x] = op("k") if x in (5, 10) or y in (8, 13) else op("o")
    for y in range(14, 24):
        for x in range(4, 12):
            figure.px[y][x] = op("k") if x in (4, 11) or y == 23 else op("b")
    path = work / "figure.png"
    write_png(path, figure)
    top: Rect = (0, 0, 16, 8)
    allowed = {op("k"), op("r"), op("y")}
    prompt = f"""The file {path} is a figure, 16 by 24 pixels. {RULES} The head of the figure starts at row 8 and covers the columns 5 to 10. The rows 0 to 7 are empty.

Draw a hat on the figure. You choose the pixels. The hat must keep these rules:
1. No pixel in the rows 8 to 23 changes.
2. Each pixel of the hat is fully opaque.
3. The hat uses only these colours: {hx('k')}, {hx('r')}, {hx('y')}.
4. The hat has at least 24 pixels.
5. The hat is one shape: each pixel of it touches another by a side or a corner, and no part is separate.
6. The hat sits on the head: at least 4 of the pixels (5, 7) to (10, 7) belong to the hat.
7. The hat has a brim that is wider than the head: it has a pixel in a column from 0 to 4 and a pixel in a column from 11 to 15.
8. The hat is the same on the left and on the right: column x mirrors column 15 - x.

Save the result to the same file.

{DONE}"""
    want = figure.copy()
    for x in range(3, 13):
        want.px[7][x] = op("k")
    for y in range(4, 7):
        for x in range(5, 11):
            want.px[y][x] = op("k") if x in (5, 10) else (op("y") if y == 6 else op("r"))
    for x in range(5, 11):
        want.px[3][x] = op("k")
    png = lambda rule: with_png(work, "figure.png", guarded(rule, 16, 24))  # noqa: E731
    rules = [
        ("rows 8 to 23 unchanged", with_png(work, "figure.png", lambda img: rule_unchanged(img, figure, [top]))),
        ("hard alpha", png(lambda img: rule_hard_alpha(img, top))),
        ("three colours", png(lambda img: rule_only(img, top, allowed))),
        ("24 pixels", png(lambda img: rule_at_least(img, top, 24))),
        ("one shape", png(lambda img: rule_one_shape(img, top))),
        ("on the head", png(lambda img: "" if sum(img.px[7][x][3] != 0 for x in range(5, 11)) >= 4 else "fewer than 4 hat pixels in row 7 above the head")),
        ("brim", png(lambda img: "" if ink(img, (0, 0, 5, 8)) and ink(img, (11, 0, 5, 8)) else "no hat pixel on one side of the head")),
        ("mirror", png(lambda img: rule_mirror(img, top))),
    ]

    def set_px(x, y, colour):
        return lambda w: change(w, "figure.png", lambda img: img.px[y].__setitem__(x, colour))

    def rows(first, last, colour=CLEAR, columns=range(16)):
        def edit(img):
            for y in range(first, last + 1):
                for x in columns:
                    img.px[y][x] = colour
        return lambda w: change(w, "figure.png", edit)

    def lifted(w):
        def edit(img):
            for y in range(0, 7):
                img.px[y] = img.px[y + 1][:]
            img.px[7] = [CLEAR] * 16
        change(w, "figure.png", edit)

    spoilers = [
        ("rows 8 to 23 unchanged", set_px(7, 10, op("r"))),
        ("hard alpha", set_px(7, 5, (190, 60, 70, 200))),
        ("three colours", set_px(7, 5, op("b"))),
        ("24 pixels", rows(3, 5)),
        ("one shape", lambda w: (set_px(1, 1, op("k"))(w), set_px(14, 1, op("k"))(w))),
        ("on the head", lifted),
        ("brim", rows(7, 7, CLEAR, [3, 4, 11, 12])),
        ("mirror", set_px(13, 7, op("k"))),
    ]
    top_json = {"x": 0, "y": 0, "width": 16, "height": 8}
    engine = {
        "rows 8 to 23 unchanged": ("figure.png", {"rule": "unchanged", "base": "base.png", "except": [top_json]}, {"base.png": figure}),
        "hard alpha": ("figure.png", {"rule": "alpha", "area": top_json}, {}),
        "three colours": ("figure.png", {"rule": "colours", "only": [hx("k"), hx("r"), hx("y")], "area": top_json}, {}),
    }
    return Built(prompt, "figure.png: 8 rules for the hat; the rows 8 to 23",
                 rules=rules, spoilers=spoilers, engine=engine, oracle={"libresprite": [edit_png_script(want, path)]})


# --- r03: a symmetric emblem ----------------------------------------------------------------------------

def r03(work: Path) -> Built:
    out = work / "emblem.png"
    line = op("k")
    four = {op("k"), op("n"), op("c"), op("w")}
    prompt = f"""Create a new PNG file at {out}: 24 by 24 pixels, transparent background. {RULES}

Draw an emblem of a shield. You choose the pixels. The emblem must keep these rules:
1. Each pixel is fully opaque or fully transparent.
2. The emblem uses exactly these four colours, and it uses each of them: {hx('k')}, {hx('n')}, {hx('c')}, {hx('w')}.
3. The emblem has at least 200 coloured pixels.
4. The four corner pixels of the picture are transparent.
5. The emblem is one shape: each coloured pixel touches another by a side or a corner, and no part is separate.
6. The emblem is the same on the left and on the right: column x mirrors column 23 - x.
7. Each coloured pixel that has a transparent pixel, or the edge of the picture, on its left, right, upper or lower side has the colour {hx('k')}.
8. At most 40 of each 100 coloured pixels have the colour {hx('k')}.

{DONE}"""
    want = Img(24, 24)
    disc(want, 11.5, 11.5, 10, line, op("c"))
    for y in range(15, 24):
        for x in range(24):
            if want.px[y][x] == op("c"):
                want.px[y][x] = op("n")
    for x, y in ((8, 7), (9, 7), (14, 7), (15, 7)):
        want.px[y][x] = op("w")
    area = (0, 0, 24, 24)
    png = lambda rule: with_png(work, "emblem.png", guarded(rule, 24, 24))  # noqa: E731

    def share(img: Img) -> str:
        all_ink = ink(img, area)
        dark = sum(img.px[y][x] == line for x, y in all_ink)
        return "" if all_ink and dark * 100 <= len(all_ink) * 40 else f"{dark} of {len(all_ink)} coloured pixels have the line colour"

    rules = [
        ("size", with_png(work, "emblem.png", lambda img: rule_size(img, 24, 24))),
        ("hard alpha", png(lambda img: rule_hard_alpha(img, area))),
        ("the four colours", png(lambda img: rule_only(img, area, four) or ("" if colours(img, area) == four else "one of the four colours is not used"))),
        ("200 pixels", png(lambda img: rule_at_least(img, area, 200))),
        ("clear corners", png(lambda img: "" if not any(img.px[y][x][3] for x, y in ((0, 0), (23, 0), (0, 23), (23, 23))) else "a corner pixel has colour")),
        ("one shape", png(lambda img: rule_one_shape(img, area))),
        ("mirror", png(lambda img: rule_mirror(img, area))),
        ("outline colour", png(lambda img: rule_outline(img, area, line))),
        ("line share", png(share)),
    ]

    def set_px(points, colour):
        def edit(img):
            for x, y in points:
                img.px[y][x] = colour
        return lambda w: change(w, "emblem.png", edit)

    def swap(old, new):
        def edit(img):
            for x, y in cells(area):
                if img.px[y][x] == old:
                    img.px[y][x] = new
        return lambda w: change(w, "emblem.png", edit)

    def half(w):
        def edit(img):
            for y in range(12, 24):
                img.px[y] = [CLEAR] * 24
            for x in range(24):
                if img.px[11][x][3]:
                    img.px[11][x] = line
            for x, y in ((8, 9), (15, 9)):
                img.px[y][x] = op("n")
        change(w, "emblem.png", edit)

    spoilers = [
        ("size", lambda w: resize(w, "emblem.png")),
        ("hard alpha", set_px([(11, 11), (12, 11)], (70, 170, 240, 100))),
        ("the four colours", swap(op("w"), op("c"))),
        ("200 pixels", half),
        ("clear corners", set_px([(0, 0), (23, 0)], line)),
        ("one shape", set_px([(0, 12), (23, 12)], line)),
        ("mirror", set_px([(8, 10)], op("w"))),
        ("outline colour", set_px([(11, 2), (12, 2)], op("c"))),
        ("line share", swap(op("c"), line)),
    ]
    engine = {
        "size": ("emblem.png", {"rule": "size", "width": 24, "height": 24}, {}),
        "hard alpha": ("emblem.png", {"rule": "alpha"}, {}),
        "the four colours": ("emblem.png", {"rule": "colours", "only": [hx(key) for key in "kncw"], "min": 4, "max": 4}, {}),
    }
    return Built(prompt, "emblem.png: 9 rules", rules=rules, spoilers=spoilers, engine=engine,
                 oracle={"libresprite": [new_png_script(want, out)]})


# --- r04: a tile with no long runs ----------------------------------------------------------------------

def r04(work: Path) -> Built:
    out = work / "tile.png"
    three = [op("g"), op("l"), op("t")]
    prompt = f"""Create a new PNG file at {out}: 16 by 16 pixels. {RULES}

Draw a ground tile of grass for a game. The tile repeats in each direction: the column after column 15 is column 0, and the row after row 15 is row 0. You choose the pixels. The tile must keep these rules:
1. Each pixel is fully opaque.
2. The tile uses exactly these three colours: {hx('g')}, {hx('l')}, {hx('t')}.
3. Each of the three colours has at least 40 pixels.
4. In a row, no more than 4 pixels in sequence have the same colour. The row repeats, so a sequence can go from column 15 to column 0.
5. In a column, no more than 4 pixels in sequence have the same colour. The column repeats, so a sequence can go from row 15 to row 0.

{DONE}"""
    want = Img(16, 16)
    for y in range(16):
        for x in range(16):
            want.px[y][x] = three[(x + y) % 3]
    area = (0, 0, 16, 16)
    png = lambda rule: with_png(work, "tile.png", guarded(rule, 16, 16))  # noqa: E731

    def runs(img: Img, along_row: bool) -> str:
        for i in range(16):
            line = [img.px[i][j] if along_row else img.px[j][i] for j in range(16)]
            if len(set(line)) == 1:
                return f"{'row' if along_row else 'column'} {i} has one colour only"
            start = next(j for j in range(16) if line[j] != line[j - 1])
            turned, run = line[start:] + line[:start], 1
            for j in range(1, 16):
                run = run + 1 if turned[j] == turned[j - 1] else 1
                if run > 4:
                    return f"{'row' if along_row else 'column'} {i} has more than 4 pixels of {name_of(turned[j])} in sequence"
        return ""

    rules = [
        ("size", with_png(work, "tile.png", lambda img: rule_size(img, 16, 16))),
        ("fully opaque", png(lambda img: "" if all(img.px[y][x][3] == 255 for x, y in cells(area)) else "a pixel is not fully opaque")),
        ("the three colours", png(lambda img: rule_only(img, area, set(three)))),
        ("40 pixels of each", png(lambda img: "" if all(sum(img.px[y][x] == c for x, y in cells(area)) >= 40 for c in three) else "a colour has fewer than 40 pixels")),
        ("runs in rows", png(lambda img: runs(img, True))),
        ("runs in columns", png(lambda img: runs(img, False))),
    ]

    def set_px(points, colour):
        def edit(img):
            for x, y in points:
                img.px[y][x] = colour
        return lambda w: change(w, "tile.png", edit)

    def two_colours(w):
        def edit(img):
            for y in range(16):
                for x in range(16):
                    img.px[y][x] = three[(x + y) % 2] if (x + y) % 16 else three[2]
        change(w, "tile.png", edit)

    spoilers = [
        ("size", lambda w: resize(w, "tile.png")),
        ("fully opaque", set_px([(3, 3)], CLEAR)),
        ("the three colours", set_px([(3, 3)], op("r"))),
        ("40 pixels of each", two_colours),
        ("runs in rows", set_px([(x % 16, 6) for x in range(14, 19)], three[0])),
        ("runs in columns", set_px([(6, y % 16) for y in range(14, 19)], three[0])),
    ]
    engine = {
        "size": ("tile.png", {"rule": "size", "width": 16, "height": 16}, {}),
        "the three colours": ("tile.png", {"rule": "colours", "only": [hx(key) for key in "glt"]}, {}),
    }
    return Built(prompt, "tile.png: 6 rules", rules=rules, spoilers=spoilers, engine=engine,
                 oracle={"libresprite": [new_png_script(want, out)]})


# --- r05: a badge on two layers -------------------------------------------------------------------------

def r05(work: Path) -> Built:
    ase, flat = work / "badge.ase", work / "badge.png"
    line = op("k")
    prompt = f"""Create a layered sprite file at {ase} (the .ase format of Aseprite and LibreSprite): 20 by 20 pixels, RGB colour, one frame, with exactly two layers. The bottom layer has the name fill. The top layer has the name line. Both layers are visible. {RULES}

Draw a round badge with a star on it. You choose the pixels. The file must keep these rules:
1. The layer line has only pixels of the colour {hx('k')}.
2. The layer fill has no pixel of the colour {hx('k')}. It has 2 or 3 colours and at least 60 pixels.
3. Each pixel of each layer is fully opaque or fully transparent.
4. No pixel has colour on both layers.
5. The line closes the fill in: each pixel beside a fill pixel (left, right, upper, lower) has colour on one of the two layers, and no fill pixel is at the edge of the picture.

Also save a flat PNG copy that shows both layers at {flat}.

{DONE}"""
    both = Img(20, 20)
    disc(both, 9.5, 9.5, 8, line, op("r"))
    for x, y in ((9, 6), (10, 6), (8, 9), (9, 9), (10, 9), (11, 9), (9, 8), (10, 8), (9, 7), (10, 7), (7, 9), (12, 9), (9, 10), (10, 10), (8, 11), (11, 11)):
        both.px[y][x] = op("y")
    fill_img, line_img = Img(20, 20), Img(20, 20)
    for x, y in cells((0, 0, 20, 20)):
        if both.px[y][x] == line:
            line_img.px[y][x] = line
        elif both.px[y][x][3]:
            fill_img.px[y][x] = both.px[y][x]
    area = (0, 0, 20, 20)

    def layers(rule: Callable[[Img, Img], str]) -> Check:
        def check() -> str:
            if not ase.is_file():
                return "badge.ase does not exist"
            try:
                got = stack.read_layers(ase)
            except Exception as error:
                return f"badge.ase cannot be read: {error}"
            names = [(layer["name"], layer["visible"]) for layer in got["layers"]]
            if got["size"] != (20, 20) or names != [("fill", True), ("line", True)]:
                return f"badge.ase is {got['size'][0]}x{got['size'][1]} with the layers {names}"
            return rule(got["layers"][0]["img"], got["layers"][1]["img"])
        return check

    def closed(fill: Img, top: Img) -> str:
        bad = [(x, y) for x, y in ink(fill, area)
               if not all(is_ink(fill, x + dx, y + dy) or is_ink(top, x + dx, y + dy) for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)))]
        return f"{len(bad)} fill pixels are open to a transparent pixel or the edge, at {at(bad)}" if bad else ""

    def flat_copy() -> str:
        try:
            got = stack.read_layers(ase)
            want = got["layers"][0]["img"].copy()
            for layer in got["layers"][1:]:
                for x, y in ink(layer["img"], area):
                    want.px[y][x] = layer["img"].px[y][x]
        except Exception as error:
            return f"badge.ase cannot be read: {error}"
        return with_png(work, "badge.png", lambda img: rule_unchanged(img, want, []))()

    rules = [
        ("two named layers", layers(lambda fill, top: "")),
        ("line colour", layers(lambda fill, top: rule_only(top, area, {line}) or rule_at_least(top, area, 1))),
        ("fill colours", layers(lambda fill, top: ("the fill has the line colour" if line in colours(fill, area) else "")
                                or rule_count(fill, area, 2, 3) or rule_at_least(fill, area, 60))),
        ("hard alpha", layers(lambda fill, top: rule_hard_alpha(fill, area) or rule_hard_alpha(top, area))),
        ("no overlap", layers(lambda fill, top: "" if not set(ink(fill, area)) & set(ink(top, area)) else "a pixel has colour on both layers")),
        ("closed", layers(closed)),
        ("flat copy", flat_copy),
    ]

    def rewrite(edit: Callable[[list], None], flat_too: bool = True):
        def spoil(w: Path) -> None:
            got = stack.read_layers(w / "badge.ase")
            parts = [[layer["name"], layer["img"], layer["visible"]] for layer in got["layers"]]
            edit(parts)
            (w / "badge.ase").unlink()
            stack.write_layers(w / "badge.ase", 20, 20, [tuple(part) for part in parts])
            if flat_too:
                out = parts[0][1].copy()
                for x, y in ink(parts[1][1], area):
                    out.px[y][x] = parts[1][1].px[y][x]
                write_png(w / "badge.png", out)
        return spoil

    def one_colour(parts):
        for x, y in cells(area):
            if parts[0][1].px[y][x] == op("y"):
                parts[0][1].px[y][x] = op("r")

    spoilers = [
        ("two named layers", rewrite(lambda parts: parts[1].__setitem__(0, "ink"))),
        ("line colour", rewrite(lambda parts: parts[1][1].px[1].__setitem__(9, op("r")))),
        ("fill colours", rewrite(one_colour)),
        ("hard alpha", rewrite(lambda parts: parts[0][1].px[9].__setitem__(9, (250, 206, 110, 90)))),
        ("no overlap", rewrite(lambda parts: parts[0][1].px[2].__setitem__(9, op("r")))),
        ("closed", rewrite(lambda parts: parts[1][1].px[2].__setitem__(9, CLEAR))),
        ("flat copy", lambda w: change(w, "badge.png", lambda img: img.px[9].__setitem__(9, op("b")))),
    ]
    script = (
        JS + "command.NewFile({width: 20, height: 20});\nconst s = app.activeSprite;\ns.layer(0).name = 'fill';\n"
        + paint_lines(fill_img, "app.activeImage")
        + "command.NewLayer({name: 'line'});\ns.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);\n"
        + paint_lines(line_img, "app.activeImage")
        + f"s.saveAs({q(ase)});\ns.saveAs({q(flat)}, true);\n"
    )
    return Built(prompt, "badge.ase: 6 rules for the two layers; badge.png: the two layers together",
                 rules=rules, spoilers=spoilers, oracle={"libresprite": [script]})


# --- r06: fewer colours, chosen by the agent ------------------------------------------------------------

def r06(work: Path) -> Built:
    scene = random_sprite(Rng(106), "kproylgtnbcw", 24, 700)
    src, out = work / "scene.png", work / "reduced.png"
    write_png(src, scene)
    area = (0, 0, 24, 24)
    before = colours(scene, area)
    assert len(before) == 12

    def far(a: RGBA, b: RGBA) -> int:
        return sum((a[i] - b[i]) ** 2 for i in range(3))

    prompt = f"""The file {src} is a picture, 24 by 24 pixels, with 12 colours. Some pixels are transparent.

Make a copy with fewer colours at {out}. You choose which colours stay. The copy must keep these rules:
1. It has the same size, and the same pixels are transparent.
2. It has at most 5 colours.
3. Each of its colours is a colour of {src.name}.
4. Each pixel has, of the colours that the copy uses, the colour that is nearest to that pixel's colour in {src.name}. The distance of two colours is (r1 - r2)^2 + (g1 - g2)^2 + (b1 - b2)^2. If two colours are equally near, either is correct.

Do not change {src.name}.

{DONE}"""
    counts = {c: sum(scene.px[y][x] == c for x, y in ink(scene, area)) for c in before}
    kept = sorted(before, key=lambda c: (-counts[c], c))[:5]
    want = scene.copy()
    for x, y in ink(scene, area):
        want.px[y][x] = min(kept, key=lambda c: (far(c, scene.px[y][x]), kept.index(c)))
    png = lambda rule: with_png(work, "reduced.png", guarded(rule, 24, 24))  # noqa: E731

    def nearest(img: Img) -> str:
        used = colours(img, area)
        bad = [(x, y) for x, y in ink(scene, area)
               if img.px[y][x][3] and far(img.px[y][x], scene.px[y][x]) > min(far(c, scene.px[y][x]) for c in used)]
        return f"{len(bad)} pixels do not have the nearest colour, at {at(bad)}" if bad else ""

    rules = [
        ("same transparent pixels", png(lambda img: "" if all((img.px[y][x][3] != 0) == (scene.px[y][x][3] != 0) for x, y in cells(area)) else "the transparent pixels differ")),
        ("hard alpha", png(lambda img: rule_hard_alpha(img, area))),
        ("at most 5 colours", png(lambda img: rule_count(img, area, 1, 5))),
        ("colours of the source", png(lambda img: rule_only(img, area, before))),
        ("nearest colour", png(nearest)),
        ("source unchanged", with_png(work, "scene.png", lambda img: rule_unchanged(img, scene, []))),
    ]
    first = ink(scene, area)[0]
    far_pixel = next((x, y) for x, y in ink(scene, area) if want.px[y][x] != kept[0] and scene.px[y][x] in kept)

    def set_px(name, point, colour):
        return lambda w: change(w, name, lambda img: img.px[point[1]].__setitem__(point[0], colour))

    spoilers = [
        ("same transparent pixels", set_px("reduced.png", first, CLEAR)),
        ("hard alpha", set_px("reduced.png", first, want.px[first[1]][first[0]][:3] + (128,))),
        ("at most 5 colours", lambda w: write_png(w / "reduced.png", scene)),
        ("colours of the source", set_px("reduced.png", first, (1, 2, 3, 255))),
        ("nearest colour", set_px("reduced.png", far_pixel, kept[0])),
        ("source unchanged", set_px("scene.png", first, (1, 2, 3, 255))),
    ]
    script = (JS + f"if (!app.open({q(src)})) throw new Error('the file did not open');\n"
              + paint_lines(want, "app.activeImage") + f"app.activeSprite.saveAs({q(out)});\n")
    engine = {
        "at most 5 colours": ("reduced.png", {"rule": "colours", "min": 1, "max": 5}, {}),
        "colours of the source": ("reduced.png", {"rule": "colours", "from": "base.png"}, {"base.png": scene}),
        "source unchanged": ("scene.png", {"rule": "unchanged", "base": "base.png"}, {"base.png": scene}),
    }
    return Built(prompt, "reduced.png: 5 rules; scene.png must not change",
                 rules=rules, spoilers=spoilers, engine=engine, oracle={"libresprite": [script]})


# --- r07: four frames of one shape ----------------------------------------------------------------------

def r07(work: Path) -> Built:
    out = work / "bounce.png"
    area = (0, 0, 64, 16)
    prompt = f"""Create a new PNG file at {out}: 64 by 16 pixels, transparent background. {RULES} The picture is a sheet of 4 frames. Each frame is 16 by 16 pixels, and frame 0 is on the left.

Draw a ball that bounces: one ball in each frame. You choose the pixels. The sheet must keep these rules:
1. Each pixel is fully opaque or fully transparent.
2. The sheet has 2 or 3 colours.
3. Each frame has one shape, with at least 20 pixels, at least 5 pixels wide and at least 5 pixels high.
4. The ball is the same in each frame, pixel for pixel. Only its position changes.
5. The ball does not move sideways: its leftmost pixel has the same distance from the left edge of its frame in each frame.
6. The ball goes down and comes back: its top row in frame 1 is lower than in frame 0, its top row in frame 2 is lower than in frame 1, and its top row in frame 3 is the same as in frame 1.

{DONE}"""
    ball = Img(16, 16)
    disc(ball, 7.5, 3.5, 3, op("k"), op("r"))
    ball.px[2][6] = op("w")
    want = Img(64, 16)
    for frame, down in enumerate((0, 3, 7, 3)):
        for x, y in ink(ball, (0, 0, 16, 16)):
            want.px[y + down][frame * 16 + x] = ball.px[y][x]

    def boxes(img: Img):
        found = []
        for frame in range(4):
            points = ink(img, (frame * 16, 0, 16, 16))
            if not points:
                return None
            x0, y0 = min(x for x, _ in points), min(y for _, y in points)
            x1, y1 = max(x for x, _ in points), max(y for _, y in points)
            found.append((x0 - frame * 16, y0, img.region(x0, y0, x1 - x0 + 1, y1 - y0 + 1), points))
        return found

    def each(rule) -> Callable[[Img], str]:
        def check(img: Img) -> str:
            found = boxes(img)
            return "a frame is empty" if found is None else rule(found)
        return guarded(check, 64, 16)

    def shape(found) -> str:
        for frame, (_, _, part, points) in enumerate(found):
            if shapes(points) != 1 or len(points) < 20 or part.w < 5 or part.h < 5:
                return f"frame {frame}: {shapes(points)} shapes, {len(points)} pixels, {part.w}x{part.h}"
        return ""

    def same(found) -> str:
        first = found[0][2]
        for frame, (_, _, part, _) in enumerate(found[1:], 1):
            if (part.w, part.h) != (first.w, first.h) or any(not same_pixel(part.px[y][x], first.px[y][x]) for x, y in cells(whole(first))):
                return f"the ball of frame {frame} differs from the ball of frame 0"
        return ""

    png = lambda rule: with_png(work, "bounce.png", rule)  # noqa: E731
    rules = [
        ("size", png(lambda img: rule_size(img, 64, 16))),
        ("hard alpha", png(guarded(lambda img: rule_hard_alpha(img, area), 64, 16))),
        ("2 or 3 colours", png(guarded(lambda img: rule_count(img, area, 2, 3), 64, 16))),
        ("one shape in each frame", png(each(shape))),
        ("same ball", png(each(same))),
        ("no move sideways", png(each(lambda found: "" if len({left for left, _, _, _ in found}) == 1 else "the ball moves sideways"))),
        ("down and back", png(each(lambda found: "" if found[0][1] < found[1][1] < found[2][1] and found[3][1] == found[1][1]
                                   else f"the top rows are {[top for _, top, _, _ in found]}"))),
    ]

    def set_px(points, colour):
        def edit(img):
            for x, y in points:
                img.px[y][x] = colour
        return lambda w: change(w, "bounce.png", edit)

    def moved(frame: int, dx: int, dy: int):
        def edit(img):
            part = img.region(frame * 16, 0, 16, 16)
            blank = Img(16, 16)
            for x, y in ink(part, (0, 0, 16, 16)):
                blank.px[y + dy][x + dx] = part.px[y][x]
            img.paste(blank, frame * 16, 0)
        return lambda w: change(w, "bounce.png", edit)

    def shrink(w):
        tiny = Img(64, 16)
        for frame, down in enumerate((0, 3, 7, 3)):
            for x in range(6, 10):
                for y in range(1, 5):
                    tiny.px[y + down][frame * 16 + x] = op("k") if x in (6, 9) or y in (1, 4) else op("r")
        write_png(w / "bounce.png", tiny)

    spoilers = [
        ("size", lambda w: resize(w, "bounce.png")),
        ("hard alpha", set_px([(frame * 16 + 7, 3 + down) for frame, down in enumerate((0, 3, 7, 3))], (190, 60, 70, 99))),
        ("2 or 3 colours", set_px([(frame * 16 + 8, 4 + down) for frame, down in enumerate((0, 3, 7, 3))], op("b"))),
        ("one shape in each frame", shrink),
        ("same ball", set_px([(16 + 8, 3 + 3)], op("w"))),
        ("no move sideways", moved(2, 2, 0)),
        ("down and back", moved(3, 0, 2)),
    ]
    engine = {
        "size": ("bounce.png", {"rule": "size", "width": 64, "height": 16}, {}),
        "hard alpha": ("bounce.png", {"rule": "alpha"}, {}),
        "2 or 3 colours": ("bounce.png", {"rule": "colours", "min": 2, "max": 3}, {}),
    }
    return Built(prompt, "bounce.png: 7 rules", rules=rules, spoilers=spoilers, engine=engine,
                 oracle={"libresprite": [new_png_script(want, out)]})


CASES = [
    Case("r01_icon_in_cell", ["rules", "sheet"], "Draw a new icon in an empty cell of a sheet, inside 8 rules", r01),
    Case("r02_hat", ["rules", "small"], "Add a hat to a figure and change nothing below it", r02),
    Case("r03_emblem", ["rules", "small"], "Draw a symmetric emblem with four colours and an outline", r03),
    Case("r04_tile", ["rules", "small"], "Draw a repeating tile with no long runs of one colour", r04),
    Case("r05_layered_badge", ["rules", "layers"], "Draw a badge on a line layer and a fill layer", r05),
    Case("r06_fewer_colours", ["rules", "small"], "Reduce a picture to five colours of the agent's choice", r06),
    Case("r07_bounce", ["rules", "sheet"], "Draw four frames of one ball that bounces", r07),
]
