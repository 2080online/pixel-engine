"""The MCP server of the engine with the Python MCP client that the benchmark uses.

    uv run --no-project --with 'mcp<2' python tests/mcp_client.py [path of the pixel-engine binary]

The default binary is target/release/pixel-engine. The script prints one line for each check and ends with
code 1 when a check fails.
"""

from __future__ import annotations

import asyncio
import base64
import shutil
import struct
import sys
import tempfile
from pathlib import Path

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

HERE = Path(__file__).resolve().parent
FAILED = []


def check(name: str, ok: bool, detail: str = "") -> None:
    print(("ok   " if ok else "FAIL ") + name + (f": {detail}" if detail and not ok else ""))
    if not ok:
        FAILED.append(name)


def texts(result) -> list[str]:
    return [block.text for block in result.content if block.type == "text"]


def pngs(result) -> list[tuple[int, int]]:
    sizes = []
    for block in result.content:
        if block.type == "image":
            data = base64.b64decode(block.data)
            assert block.mimeType == "image/png" and data[:8] == b"\x89PNG\r\n\x1a\n"
            sizes.append(struct.unpack(">II", data[16:24]))
    return sizes


async def main(binary: str) -> None:
    work = Path(tempfile.mkdtemp(prefix="pixel-engine-mcp-")).resolve()
    try:
        async with stdio_client(StdioServerParameters(command=binary, args=["mcp", "--allow-all"])) as (read, write):
            async with ClientSession(read, write) as session:
                hello = await session.initialize()
                check("the server gives its name", hello.serverInfo.name == "pixel-engine", str(hello.serverInfo))
                print("     protocol revision:", hello.protocolVersion)
                tools = {tool.name: tool for tool in (await session.list_tools()).tools}
                check("three tools", sorted(tools) == ["get_docs", "run_script", "view_sprite"], str(sorted(tools)))
                check("run_script needs a script", tools["run_script"].inputSchema.get("required") == ["script"])
                check("view_sprite needs a path", tools["view_sprite"].inputSchema.get("required") == ["path"])

                plain = await session.call_tool("run_script", {"script": "console.log('a', 1 + 1);"})
                check("printed text", not plain.isError and texts(plain) == ["a 2\n"], str(texts(plain)))

                script = (
                    "command.NewFile({width: 4, height: 2});\n"
                    "app.activeImage.putPixel(1, 0, app.pixelColor.rgba(255, 0, 0, 255));\n"
                    f"app.activeSprite.saveAs('{work}/one.png');\nconsole.log('saved');"
                )
                saved = await session.call_tool("run_script", {"script": script})
                check("a saved sprite gives a line and a picture",
                      not saved.isError and texts(saved)[0] == "saved\n" and texts(saved)[1].startswith(f"Saved {work}/one.png: 4x2 pixels")
                      and pngs(saved) == [(128, 64)], str(texts(saved)) + str(pngs(saved)))
                check("the file is on the disk", (work / "one.png").is_file())
                quiet = await session.call_tool("run_script", {"script": script, "view": False})
                check("view false gives no picture", not quiet.isError and pngs(quiet) == [] and "Saved " in texts(quiet)[0])

                broken = await session.call_tool("run_script", {"script": "console.log('x');\napp.activeSprit;"})
                check("a script error has the error flag and the line",
                      broken.isError and texts(broken)[0].startswith("x\nError at line 2, column 1: TypeError: app has no property \"activeSprit\".")
                      and texts(broken)[0].endswith("\n  2 | app.activeSprit;\n"), str(texts(broken)))

                view = await session.call_tool("view_sprite", {"path": f"{work}/one.png", "scale": 3})
                check("view_sprite gives a text and an image",
                      not view.isError and texts(view)[0].startswith("one.png: 4x2 pixels, rgb, 1 layer, 1 frame.") and pngs(view) == [(12, 6)],
                      str(texts(view)) + str(pngs(view)))
                missing = await session.call_tool("view_sprite", {"path": f"{work}/none.png"})
                check("view_sprite of a missing file is an error", missing.isError and "no file at" in texts(missing)[0])

                guide = await session.call_tool("get_docs", {})
                check("get_docs gives the guide", not guide.isError and texts(guide)[0].startswith("# How a script runs"))
                part = await session.call_tool("get_docs", {"topic": "reference", "section": "Image"})
                check("get_docs gives one section", texts(part)[0].startswith("# Image\n") and "# Selection" not in texts(part)[0])
                wrong = await session.call_tool("get_docs", {"topic": "commands"})
                check("an unknown topic is an error", wrong.isError and "guide, reference, examples" in texts(wrong)[0])

                try:
                    none = await session.call_tool("run_script", {})
                    check("a call with no script is refused", none.isError, str(texts(none)))
                except Exception as error:  # The client can raise the protocol error.
                    check("a call with no script is refused", True, str(error))
                after = await session.call_tool("run_script", {"script": "console.log('still here');"})
                check("the server answers after a refused call", texts(after) == ["still here\n"])
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f"{'FAILED: ' + ', '.join(FAILED) if FAILED else 'all checks passed'}")
    sys.exit(1 if FAILED else 0)


if __name__ == "__main__":
    asyncio.run(main(sys.argv[1] if len(sys.argv) > 1 else str(HERE.parent / "target" / "release" / "pixel-engine")))
