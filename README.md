<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.png">
    <img alt="pixel-engine" src="docs/images/logo-light.png" width="564">
  </picture>
</h1>

![A pixel art lighthouse at sunset, shown in five build stages from silhouette to finished art](docs/images/hero.png)

pixel-engine lets an AI agent make and edit pixel art by writing short scripts. The agent sends JavaScript, the engine draws, and the agent gets back a picture of what it made. It runs as a command line tool or as an MCP server, from one binary with nothing else to install.

It reads and writes PNG files and layered `.ase` files, so a person can open the results in LibreSprite or Aseprite and carry on by hand.

## Why use it

Pixel art is exact work. Every pixel sits on a grid, the palette is small and the size is fixed. An image generator can get close to the look, but it often misses those three things. pixel-engine gives an agent the same kind of tools a pixel artist has, so each pixel is placed on purpose and the result has the size and the palette you asked for.

- **The agent sees its own work.** Every run returns an enlarged picture of each sprite the script saved, so the agent can look, judge and correct.
- **Edits are easy to trust.** When a script changes an existing file, the result says how many pixels changed and where, and shows before, after and the changed pixels in magenta.
- **Errors teach.** A wrong name or value stops the script with the line, the cause and the list of valid names. Agents recover in one step instead of guessing.
- **It works on files you drew.** Give the agent an `.ase` file you made, let it change the art and carry on by hand. An indexed file stays indexed with its palette in the same order, and your layer groups, tags and slices are still there.
- **Proper drawing tools.** Pencil, eraser and filled contour strokes with brush size, angle and pressure. Lines, rectangles, ellipses and flood fill. Eight inks, selections, layers and animation frames.
- **Rules you can prove.** `pixel-engine check` confirms that a file has the right size, stays inside a palette, has clean alpha, or changed only where it was meant to. It runs in a build script or CI with no agent involved.
- **Files stay where you allow.** The engine reads and writes only inside the folders you name.
- **Art you can rebuild.** The script is the source. Keep it beside the art and the same script gives the same file again.

In our [benchmark](docs/benchmark.md) of 25 art tasks, Claude Haiku 5.5 passed 75 of 75 runs and needed fewer than two tool calls per task on average.

## Install

Each [release](https://github.com/2080online/pixel-engine/releases/latest) has a ready-made binary for macOS on Apple silicon, for Linux on arm64 and x86-64, and for 64-bit Windows 10 and 11. Download the archive for your system in a terminal, unpack it and put the binary somewhere on your `PATH`.

### macOS

```bash
curl -LO https://github.com/2080online/pixel-engine/releases/download/v0.1.1/pixel-engine-0.1.1-aarch64-apple-darwin.tar.gz
tar -xzf pixel-engine-0.1.1-aarch64-apple-darwin.tar.gz
sudo mkdir -p /usr/local/bin
sudo cp pixel-engine-0.1.1-aarch64-apple-darwin/pixel-engine /usr/local/bin/
pixel-engine --version
```

The macOS binary is not notarised by Apple. A download with `curl` runs as it is. If you download the archive with a web browser, macOS marks it and refuses to run the binary, so remove the mark once after you unpack it:

```bash
xattr -d com.apple.quarantine pixel-engine-0.1.1-aarch64-apple-darwin/pixel-engine
```

### Linux

The steps are the same as on a Mac. The archive name ends in `aarch64-unknown-linux-gnu` or `x86_64-unknown-linux-gnu`, and the binary needs glibc 2.35 or newer.

### Windows

In PowerShell:

```powershell
curl.exe -LO https://github.com/2080online/pixel-engine/releases/download/v0.1.1/pixel-engine-0.1.1-x86_64-pc-windows-msvc.zip
Expand-Archive pixel-engine-0.1.1-x86_64-pc-windows-msvc.zip -DestinationPath .
.\pixel-engine-0.1.1-x86_64-pc-windows-msvc\pixel-engine.exe --version
```

Move `pixel-engine.exe` to a folder you want to keep it in, then add that folder to your `PATH` or use the full path of the program.

The Windows binary is not signed. If you download the archive with a web browser, Windows marks it and may warn you when you run the program. Remove the mark before you unpack the archive:

```powershell
Unblock-File pixel-engine-0.1.1-x86_64-pc-windows-msvc.zip
```

The program uses the Microsoft Visual C++ runtime, which most PCs already have. If Windows says that `VCRUNTIME140.dll` is missing, install the x64 runtime from [Microsoft's download page](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist).

`SHA256SUMS` on the release page has the checksum of each archive.

### Build from source

You need a recent stable Rust toolchain. On Windows, Rust also needs the C++ build tools of Visual Studio, and its installer offers them.

```bash
git clone https://github.com/2080online/pixel-engine
cd pixel-engine
cargo build --release
```

The binary is `target/release/pixel-engine`, or `pixel-engine.exe` on Windows. It builds and passes its tests on macOS (arm64), Linux (arm64 and x86-64) and Windows (x86-64).

## Quick start

Save this as `gem.js`:

```js
const col = app.pixelColor;
const key = {k: col.rgba(20, 24, 36, 255), r: col.rgba(190, 60, 70, 255)};
const rows = [
  '.kkk.',
  'krrrk',
  'krrrk',
  '.kkk.',
];
const sprite = command.NewFile({width: rows[0].length, height: rows.length});
const image = app.activeImage;
rows.forEach((row, y) => {
  for (let x = 0; x < row.length; x++) if (row[x] !== '.') image.putPixel(x, y, key[row[x]]);
});
sprite.saveAs('/full/path/to/art/gem.png');
```

Run it, then look at the result:

```bash
pixel-engine run gem.js --allow /full/path/to/art --view /full/path/to/art/views
pixel-engine view /full/path/to/art/gem.png --out /full/path/to/art/gem-big.png
```

On Windows, write paths with forward slashes, such as `C:/art/gem.png`. In a JavaScript string a backslash starts an escape, so `'C:\new'` is not the path it looks like.

`run` prints what the script printed and one line for each sprite it saved. `--view` also writes an enlarged picture of each saved sprite into that folder.

## Use it with an AI agent

Start the MCP server over standard input and output, and name the folder the agent may work in:

```bash
pixel-engine mcp --allow /full/path/to/art
```

In Claude Code:

```bash
claude mcp add pixel-engine -- /full/path/to/pixel-engine mcp --allow /full/path/to/art
```

In a client that takes a JSON configuration:

```json
{
  "mcpServers": {
    "pixel-engine": {
      "command": "/full/path/to/pixel-engine",
      "args": ["mcp", "--allow", "/full/path/to/art"]
    }
  }
}
```

On Windows the command is the path of the program, such as `C:/tools/pixel-engine.exe`, and the folder is a path such as `C:/art`.

The server offers three tools:

| Tool | What it does |
| --- | --- |
| `run_script` | Runs a JavaScript script that makes or changes sprites. Returns the printed text, then a picture of each sprite the script saved. |
| `view_sprite` | Shows a PNG or `.ase` file as an enlarged picture, one image per frame. The file does not change. |
| `get_docs` | Returns the script documentation: `guide`, `reference` or `examples`. |

The description of `run_script` carries the core calls, so most agents write a working script on the first try without reading the documentation.

### Notes for agents

If you are an AI agent reading this to learn the tool, these are the facts that matter.

- A script is the body of an async JavaScript function. `await` and `return` work at the top level.
- Every run starts empty. No sprite is open at the start and nothing stays open afterwards.
- Open a file with `app.open(path)` or make one with `command.NewFile({width, height})`. Both return the sprite.
- Save before the script ends, with `sprite.save()` or `sprite.saveAs(path)`. Only saved sprites come back as pictures.
- Give every path in full. The server accepts absolute paths only, and only inside its allowed folders. On Windows, write a path as `C:/art/potion.png`.
- A colour is one number from `app.pixelColor.rgba(red, green, blue, alpha)`, in every sprite. In an indexed file the save finds the palette index of each colour.
- Tool positions are sprite positions. After a tool call the cel's image shrinks to its visible pixels, so read `cel.x` and `cel.y` again before you use image positions.
- A selection limits the drawing tools. It does not limit `putPixel`.
- `sprite.grid()` returns the pixels as text when you want to read exact values instead of looking at a picture.
- A name that does not exist is an error, not `undefined`. Read the message. It lists the valid names.
- A run has 60 seconds by default.
- Call `get_docs` with topic `reference` when you need the values of a drawing tool, a selection or a rule.

A good working loop: write the script, look at the returned picture, fix what is wrong, and run it again. When you edit an existing file, read the change report and confirm that only the intended area changed.

## What a script can do

![Three icons drawn by a script: a potion, a gem and a key](docs/images/icons.png)

These icons were drawn by [examples/icons.js](examples/icons.js). The picture is the enlarged view that the engine returns to the agent.

```js
const col = app.pixelColor;
const ink = col.rgba(20, 24, 36, 255), wood = col.rgba(150, 100, 60, 255);
const sprite = command.NewFile({width: 48, height: 32});

// A filled shape through points, then its outline on a second layer.
const shape = [[6, 10], [24, 4], [42, 10], [40, 26], [8, 26]];
tools.stroke({tool: 'contour', points: shape, color: wood});
command.NewLayer({name: 'ink'});
tools.stroke({points: shape.concat([shape[0]]), color: ink});

// The third number of a point is the pressure: the brush is thin at the ends.
tools.stroke({points: [[10, 18, 0.2], [24, 14, 1], [38, 18, 0.2]], color: ink, brush: {type: 'circle', size: 4}});

sprite.saveAs('/full/path/to/art/plank.ase');        // keeps the layers
sprite.saveAs('/full/path/to/art/plank.png', true);  // a flat copy
```

| Area | Calls |
| --- | --- |
| Sprites and files | `app.open`, `command.NewFile`, `sprite.save`, `sprite.saveAs`, `command.SpriteSize`, `command.CropSprite` |
| Pixels | `image.getPixel`, `image.putPixel`, `image.getImageData`, `image.putImageData`, `image.clear` |
| Drawing tools | `tools.stroke` (pencil, eraser, contour), `tools.line`, `tools.rectangle`, `tools.ellipse`, `tools.fill` |
| Selections | `selection.select`, `lasso`, `polygon`, `magicWand`, with replace, add and subtract modes |
| Layers and frames | `command.NewLayer`, `command.NewFrame`, `sprite.layer`, `layer.cel`, `layer.createCel` |
| Inspection | `sprite.grid`, `console.log` |
| Checks | `app.check` |
| Other files | `fs.readFile`, `fs.writeFile`, `fs.listDir`, `fs.stat`, `fs.copyFile`, `fs.deleteFile` |
| Colour mode | `sprite.colorMode`, `command.ChangePixelFormat` (to RGB) |
| Undo | `command.Undo`, `app.transaction` |

A larger piece is built in passes. This is the scene from the top of the page, shown whole at each of its five passes: silhouette, flat colours, shading, detail and dithering.

![The same lighthouse scene, shown whole at each of the five build stages](docs/images/hero-stages.gif)

The full documentation ships inside the binary:

```bash
pixel-engine docs guide
pixel-engine docs reference tools
pixel-engine docs examples
```

## Sprite sheets

![A sprite sheet of an armoured knight: a six-frame walk cycle in four directions](docs/images/knight-sprite-sheet.png)

This walk cycle was drawn with pixel-engine. It has six frames in each of four directions, in 32×48 pixel cells, with 16 colours and a transparent background. The picture shows it at three times its size on a flat backdrop. The sheet itself is [knight-sprite-sheet-1x.png](docs/images/knight-sprite-sheet-1x.png).

![The knight walking in the four directions, side by side](docs/images/knight-walk.gif)

A sheet is an ordinary sprite, so every call works on it. A few are made for this kind of work:

- Cut one cell out with `sprite.selection.select(x, y, width, height)` and `command.CropSprite()`.
- Check that a sheet is a whole number of cells with the `size` rule and its `cell` value.
- Prove that an edit touched one cell and nothing else with the `unchanged` rule and its `except` list.
- Build an animation as frames with `command.NewFrame()`. Save it as one `.ase` file, or as a PNG, which gives one numbered file for each frame.

## See what a save changed

When a script saves over a file that existed before the run, the result reports the change. [examples/recolour-potion.js](examples/recolour-potion.js) turns the red potion green and gives this result:

```
140 pixels changed
Saved /work/icons.png: 96x32 pixels, 1 layer, 1 frame. 140 pixels of 3072 differ from the file before the run, from (8, 18) to (23, 27). The picture shows it at scale 5.
The change from (6, 16) to (25, 29) at scale 8: before the run, now, and the changed pixels in magenta.
```

![The changed area three times: before, after, and the changed pixels in magenta](docs/images/change-report.png)

The second picture shows the changed area three times side by side: before, after, and the changed pixels in magenta. An agent that was asked to fix one icon on a sheet can confirm that it touched nothing else.

## Work on your own Aseprite files

You and an agent can take turns on one `.ase` or `.aseprite` file. Draw a base by hand and ask for a change, then open the result in Aseprite, fix what you want and hand it back.

- An indexed or grey-scale file keeps its colour mode. Scripts draw with ordinary RGBA colours, and the save turns them back into palette indexes.
- The palette keeps its order, and a pixel whose colour did not change keeps its index, even when two entries have the same colour.
- A new colour goes at the end of the palette, and the result names the colour and its index. If the palette is already full at 256 colours, the save stops with an error and your file is not touched.
- Every Aseprite blend mode shows in the pictures, so you can keep shadows on a multiply layer and light on a screen layer.
- Layer groups, tags, slices, user data, the grid and the colour profile come back as they were. Slices move with the art when a script crops or resizes the sprite.

A file with a tilemap layer does not open yet. The script gets an error that says so.

## Check rules

`pixel-engine check` proves that files keep a set of rules. It reads the files and changes nothing.

```json
{ "file": "icons.png",
  "rules": [
    { "rule": "size", "cell": [16, 16] },
    { "rule": "colours", "max": 12, "from": "palette.png" },
    { "rule": "alpha" },
    { "rule": "unchanged", "base": "icons-before.png", "except": [{ "cell": [3, 1], "size": [16, 16] }], "name": "only cell 3,1 changes" } ] }
```

```
icons.png
  pass  size
  FAIL  colours: #283cc8 is not a permitted colour, at (20,4), (21,4), (22,4) and 45 more
  pass  alpha
  pass  only cell 3,1 changes
1 of 4 rules fail.
```

| Rule | What it proves |
| --- | --- |
| `size` | An exact width or height, or a whole number of cells |
| `colours` | The number of colours, and that each colour is in a permitted list or palette file |
| `alpha` | Every pixel is fully opaque or fully transparent |
| `unchanged` | Every pixel outside the named areas matches a base file |
| `layers` | The layer names, bottom to top |

The exit code is 0 when all rules pass, 1 when a rule fails or a file is missing, and 2 when the rules file itself is wrong. `--format json` gives a report for programs. A script can run the same rules on the open sprite before it saves, with `app.check(rules)`.

## File access

`run` and `mcp` need `--allow <folder>` or `--allow-all`. There is no default, so a limit is never off by accident.

- `--allow` limits scripts and `view_sprite` to that folder and the folders inside it. Give it once for each folder.
- `--allow-all` removes the limit.
- The engine resolves `..` and symbolic links before it checks a path. A path outside the folders is an error, and nothing is read or written.
- `view` and `check` read the files named on their command line, with no limit.

The check does not cover a link that changes between the check and the use of the file.

## Limits

- New sprites are RGB, and every PNG is saved as RGB. An indexed or grey-scale `.ase` file keeps its colour mode, but a script cannot turn an RGB sprite into one.
- An `.ase` file with a tilemap layer is an error, and so is an indexed file whose palette changes between frames.
- PNG and `.ase` are the only image formats. The GIFs on this page were assembled from PNG frames with another tool.
- A script sees the layers of a group as a flat list, with the group's name in front of each layer name. The saved file still has the groups.
- The opacity and the blend mode of a layer group stay in the file, but the pictures do not show them.
- No curve tool, text tool, spray, blur or jumble, and no brush made from an image.
- One picture can be at most 65,535 pixels on a side and 268,435,456 pixels in all.
- A run has 60 seconds (`--time-limit` changes it), 1 GB of JavaScript memory and 200,000 characters of output.

## Development

```bash
cargo test
```

The test suite covers the file formats, the script API, every error case, the command line, the MCP server, the folder limit and the file readers against damaged input.

- [docs/development.md](docs/development.md): the source layout, the tests, the comparison tests against LibreSprite, and the Linux and Windows builds.
- [docs/libresprite-compatibility.md](docs/libresprite-compatibility.md): what the engine shares with LibreSprite's script API and where it differs.
- [docs/benchmark.md](docs/benchmark.md): the agent benchmark and its results.
- [docs/release.md](docs/release.md): the release steps.

## Licence

GPL-2.0-only. See [LICENSE](LICENSE) and [NOTICE.md](NOTICE.md). The pictures and files you make with the engine are yours.
