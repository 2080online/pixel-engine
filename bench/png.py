"""A small PNG reader and writer for the benchmark's fixtures and checks. Standard library only.

An image is an `Img`: width, height and one RGBA tuple for each pixel. The reader handles the PNG files that
an art tool writes: 8 bits per channel, no interlace, colour types grey, RGB, palette, grey + alpha and RGBA.
"""

from __future__ import annotations

import struct
import zlib
from pathlib import Path

RGBA = tuple[int, int, int, int]
CLEAR: RGBA = (0, 0, 0, 0)


class Img:
    """A picture in memory. `px[y][x]` is an (r, g, b, a) tuple."""

    def __init__(self, width: int, height: int, fill: RGBA = CLEAR):
        self.w, self.h = width, height
        self.px = [[fill] * width for _ in range(height)]

    def copy(self) -> "Img":
        other = Img(self.w, self.h)
        other.px = [row[:] for row in self.px]
        return other

    def region(self, x: int, y: int, width: int, height: int) -> "Img":
        out = Img(width, height)
        for j in range(height):
            out.px[j] = self.px[y + j][x:x + width]
        return out

    def paste(self, other: "Img", x: int, y: int) -> None:
        """Replace a rectangle with `other`, transparent pixels included."""
        for j in range(other.h):
            self.px[y + j][x:x + other.w] = other.px[j]


def same_pixel(a: RGBA, b: RGBA) -> bool:
    """Two pixels are the same picture when both are fully transparent, or when all four values agree."""
    return (a[3] == 0 and b[3] == 0) or a == b


def difference(got: Img, want: Img, limit: int = 3) -> str:
    """An empty text when the pictures are the same, else the first differences in words."""
    if (got.w, got.h) != (want.w, want.h):
        return f"size is {got.w}x{got.h}, expected {want.w}x{want.h}"
    bad = [(x, y) for y in range(want.h) for x in range(want.w) if not same_pixel(got.px[y][x], want.px[y][x])]
    if not bad:
        return ""
    shown = "; ".join(f"({x},{y}) is {got.px[y][x]}, expected {want.px[y][x]}" for x, y in bad[:limit])
    return f"{len(bad)} of {want.w * want.h} pixels differ: {shown}"


def _chunk(kind: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)


def write_png(path: Path, img: Img) -> None:
    rows = b"".join(b"\x00" + bytes(v for p in row for v in p) for row in img.px)
    data = (
        b"\x89PNG\r\n\x1a\n"
        + _chunk(b"IHDR", struct.pack(">IIBBBBB", img.w, img.h, 8, 6, 0, 0, 0))
        + _chunk(b"IDAT", zlib.compress(rows, 9))
        + _chunk(b"IEND", b"")
    )
    Path(path).write_bytes(data)


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    return a if pa <= pb and pa <= pc else (b if pb <= pc else c)


def read_png(path: Path) -> Img:
    data = Path(path).read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path} is not a PNG file")
    pos, idat, palette, alpha, header = 8, [], None, None, None
    while pos < len(data):
        (length,), kind = struct.unpack(">I", data[pos:pos + 4]), data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"PLTE":
            palette = [tuple(body[i:i + 3]) for i in range(0, len(body), 3)]
        elif kind == b"tRNS":
            alpha = body
        elif kind == b"IDAT":
            idat.append(body)
        elif kind == b"IEND":
            break
    if header is None:
        raise ValueError(f"{path} has no header")
    width, height, depth, colour, _, _, interlace = header
    if depth != 8 or interlace != 0 or colour not in (0, 2, 3, 4, 6):
        raise ValueError(f"{path}: this reader does not handle depth {depth}, colour type {colour}, interlace {interlace}")
    size = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[colour]
    raw = zlib.decompress(b"".join(idat))
    stride = width * size
    img = Img(width, height)
    previous = bytearray(stride)
    offset = 0
    for y in range(height):
        kind = raw[offset]
        line = bytearray(raw[offset + 1:offset + 1 + stride])
        offset += 1 + stride
        if kind == 1:
            for i in range(size, stride):
                line[i] = (line[i] + line[i - size]) & 255
        elif kind == 2:
            for i in range(stride):
                line[i] = (line[i] + previous[i]) & 255
        elif kind == 3:
            for i in range(stride):
                left = line[i - size] if i >= size else 0
                line[i] = (line[i] + ((left + previous[i]) >> 1)) & 255
        elif kind == 4:
            for i in range(stride):
                left = line[i - size] if i >= size else 0
                upper_left = previous[i - size] if i >= size else 0
                line[i] = (line[i] + _paeth(left, previous[i], upper_left)) & 255
        elif kind != 0:
            raise ValueError(f"{path}: unknown filter {kind}")
        row = img.px[y]
        for x in range(width):
            v = line[x * size:(x + 1) * size]
            if colour == 6:
                row[x] = (v[0], v[1], v[2], v[3])
            elif colour == 2:
                transparent = alpha is not None and len(alpha) >= 6 and (v[0], v[1], v[2]) == (alpha[1], alpha[3], alpha[5])
                row[x] = (v[0], v[1], v[2], 0 if transparent else 255)
            elif colour == 3:
                r, g, b = palette[v[0]]
                row[x] = (r, g, b, alpha[v[0]] if alpha is not None and v[0] < len(alpha) else 255)
            elif colour == 4:
                row[x] = (v[0], v[0], v[0], v[1])
            else:
                transparent = alpha is not None and len(alpha) >= 2 and v[0] == alpha[1]
                row[x] = (v[0], v[0], v[0], 0 if transparent else 255)
        previous = line
    return img
