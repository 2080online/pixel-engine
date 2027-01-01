"""The stacks under test, and the reference reader and writer for layered files.

A stack is an MCP server that gives an agent its art tools: the LibreSprite MCP server (today's stack) and
the engine of this repository (`cargo build --release` makes its binary).
The reader and writer of `.ase` files use the LibreSprite binary directly. They do not use the stack under
test, so they are the same reference for every stack.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from png import CLEAR, Img

HERE = Path(__file__).resolve().parent
# The paths of the programs come from variables, so that no file of the benchmark names a machine.
# The files in `stacks/` name the same variables as `${NAME}`; the agent's command line fills them in too.
LIBRESPRITE_BIN = os.environ.setdefault("BENCH_LIBRESPRITE_BIN", shutil.which("libresprite") or "libresprite")
os.environ.setdefault("BENCH_PIXEL_ENGINE_BIN", str(HERE.parent / "target" / "release" / "pixel-engine"))

STACKS = {
    "libresprite": {
        "config": HERE / "stacks" / "libresprite.json",
        "server": "libresprite",
        "tools": ["run_script", "get_docs", "view_sprite"],
    },
    "pixel-engine": {
        "config": HERE / "stacks" / "pixel-engine.json",
        "server": "pixel-engine",
        "tools": ["run_script", "get_docs", "view_sprite"],
        # The engine runs the reference scripts of the LibreSprite stack with no change.
        "oracle": "libresprite",
    },
}


class ToolText(str):
    """The text of a tool result, with the error flag of the protocol."""

    flagged = False


def result_text(text: str) -> str:
    """The text of a tool result. Claude Code shows a structured result as JSON with one `result` field."""
    if text.startswith('{"result":'):
        try:
            return str(json.loads(text)["result"])
        except (ValueError, KeyError, TypeError):
            pass
    return text


_SCRIPT_ERROR = re.compile(r"(^|\n)Error in script: ")


def is_tool_error(stack: str, tool: str, text: str, flagged: bool) -> bool:
    """True when a tool call failed: the protocol's error flag, or the script error line of the LibreSprite server.

    Only the result of a script run counts by its text: the documentation quotes the same words.
    """
    return flagged or (tool.endswith("run_script") and bool(_SCRIPT_ERROR.search(text)))


def allowed_tools(stack: str) -> list[str]:
    entry = STACKS[stack]
    return [f"mcp__{entry['server']}__{tool}" for tool in entry["tools"]]


def server_entry(stack: str) -> dict:
    entry = STACKS[stack]
    return _fill(json.loads(entry["config"].read_text())["mcpServers"][entry["server"]])


def _fill(value):
    """Replace each `${NAME}` in the strings of a server entry with the variable of that name."""
    if isinstance(value, dict):
        return {key: _fill(item) for key, item in value.items()}
    if isinstance(value, list):
        return [_fill(item) for item in value]
    if isinstance(value, str):
        return re.sub(r"\$\{(\w+)\}", _variable, value)
    return value


def _variable(match: re.Match) -> str:
    name = match.group(1)
    if name not in os.environ:
        raise SystemExit(f"the stack file names ${{{name}}}, but the variable {name} is not set (README, \"Benchmark\")")
    return os.environ[name]


async def run_scripts(stack: str, scripts: list[str]) -> list[str]:
    """Run reference scripts through the stack's own MCP server. Returns the text of each result."""
    from mcp import ClientSession, StdioServerParameters
    from mcp.client.stdio import stdio_client

    entry = server_entry(stack)
    params = StdioServerParameters(
        command=entry["command"], args=entry.get("args", []), env={**os.environ, **entry.get("env", {})}
    )
    texts = []
    async with stdio_client(params) as (read, write):
        async with ClientSession(read, write) as session:
            await session.initialize()
            for script in scripts:
                result = await session.call_tool("run_script", {"script": script})
                text = ToolText("\n".join(block.text for block in result.content if block.type == "text"))
                text.flagged = bool(result.isError)
                texts.append(text)
    return texts


# --- The LibreSprite binary as the reference for layered files -------------------------------------------

def _raw(script: str, limit: float = 60.0) -> list[str]:
    """Run one script in a one-shot LibreSprite with its own home folder. Returns the lines that start with @@."""
    root = Path(tempfile.mkdtemp(prefix="bench-ref-"))
    try:
        home = root / "home"
        home.mkdir()
        path = root / "ref.js"
        path.write_text(script)
        env = dict(os.environ, HOME=str(home), CFFIXED_USER_HOME=str(home))
        done = subprocess.run(
            [LIBRESPRITE_BIN, "--batch", "--script", str(path)],
            cwd=str(root), env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=limit,
        )
        out = done.stdout.decode(errors="replace") + done.stderr.decode(errors="replace")
        lines = [line[2:] for line in out.splitlines() if line.startswith("@@")]
        if not lines or lines[-1] != "END":
            raise RuntimeError("the reference LibreSprite run did not end: " + out[-600:])
        return lines[:-1]
    finally:
        shutil.rmtree(root, ignore_errors=True)


_READ = r"""
const col = app.pixelColor;
const hex2 = function (n) { return (n < 16 ? '0' : '') + n.toString(16); };
if (!app.open(PATH)) { console.log('@@E|LibreSprite did not open the file'); }
else {
  const s = app.activeSprite;
  console.log('@@S|' + s.width + '|' + s.height + '|' + s.layerCount + '|' + s.totalFrames + '|' + (s.colorMode === ColorMode.RGB ? 'rgb' : 'other'));
  for (let i = 0; i < s.layerCount; i++) {
    const L = s.layer(i);
    const c = L.cel(0);
    const im = c ? c.image : null;
    console.log('@@L|' + i + '|' + (L.isVisible ? 1 : 0) + '|' + (c ? c.x : 0) + '|' + (c ? c.y : 0) + '|' + (im ? im.width : 0) + '|' + (im ? im.height : 0) + '|' + encodeURIComponent(L.name));
    if (!im) continue;
    for (let y = 0; y < im.height; y++) {
      let row = '';
      for (let x = 0; x < im.width; x++) {
        const v = im.getPixel(x, y);
        row += hex2(col.rgbaR(v)) + hex2(col.rgbaG(v)) + hex2(col.rgbaB(v)) + hex2(col.rgbaA(v));
      }
      console.log('@@P|' + i + '|' + y + '|' + row);
    }
  }
}
console.log('@@END');
"""


def read_layers(path: Path) -> dict:
    """Read a layered file: {'size': (w, h), 'frames': n, 'layers': [{'name', 'visible', 'img'}]}, bottom layer first.

    Each layer's picture has the size of the sprite: the position of its image is applied.
    """
    from urllib.parse import unquote

    lines = _raw("const PATH = " + json.dumps(str(path)) + ";\n" + _READ)
    sprite, layers = None, []
    for line in lines:
        part = line.split("|")
        if part[0] == "E":
            raise ValueError(part[1])
        if part[0] == "S":
            if part[5] != "rgb":
                raise ValueError("the file is not an RGB sprite")
            sprite = (int(part[1]), int(part[2]), int(part[4]))
        elif part[0] == "L":
            if int(part[5]) > 480:
                raise ValueError("this reader handles images up to 480 pixels wide")
            layers.append({
                "name": unquote(part[7]), "visible": part[2] == "1", "at": (int(part[3]), int(part[4])),
                "img": Img(sprite[0], sprite[1]),
            })
        elif part[0] == "P":
            layer = layers[int(part[1])]
            y = int(part[2]) + layer["at"][1]
            row = part[3]
            for i in range(len(row) // 8):
                x = i + layer["at"][0]
                if 0 <= x < sprite[0] and 0 <= y < sprite[1]:
                    v = row[i * 8:i * 8 + 8]
                    layer["img"].px[y][x] = (int(v[0:2], 16), int(v[2:4], 16), int(v[4:6], 16), int(v[6:8], 16))
    if sprite is None:
        raise ValueError("no sprite")
    return {"size": sprite[:2], "frames": sprite[2], "layers": layers}


def write_layers(path: Path, width: int, height: int, layers: list[tuple[str, Img, bool]]) -> None:
    """Write a layered `.ase` file with the reference LibreSprite: layers are (name, picture, visible), bottom first."""
    lines = [
        "const col = app.pixelColor;",
        f"command.NewFile({{width: {width}, height: {height}}});",
        "const s = app.activeSprite;",
    ]
    for index, (name, img, visible) in enumerate(layers):
        if index == 0:
            lines.append(f"s.layer(0).name = {json.dumps(name)};")
        else:
            lines.append(f"command.NewLayer({{name: {json.dumps(name)}}});")
            lines.append("s.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);")
        lines.append("{ const im = app.activeImage;")
        for y in range(height):
            for x in range(width):
                p = img.px[y][x]
                if p != CLEAR:
                    lines.append(f"im.putPixel({x}, {y}, col.rgba({p[0]}, {p[1]}, {p[2]}, {p[3]}));")
        lines.append("}")
    for index, (_, _, visible) in enumerate(layers):
        if not visible:
            lines.append(f"s.layer({index}).isVisible = false;")
    lines.append(f"command.SaveFileAs({{filename: {json.dumps(str(path))}}});")
    lines.append("console.log('@@END');")
    _raw("\n".join(lines))
    if not Path(path).is_file():
        raise RuntimeError(f"the reference LibreSprite did not write {path}")
