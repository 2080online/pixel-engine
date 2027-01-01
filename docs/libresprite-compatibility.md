# LibreSprite compatibility

The engine draws the same pixels and writes the same file contents as LibreSprite, and its script objects have the names of LibreSprite's script API. A script or a drawing library written for LibreSprite's script API runs with no change, apart from the differences on this page. `tests/script_libresprite.rs` and `tests/tools_libresprite.rs` compare the two programs (see [development.md](development.md)).

## Script API differences

- `app.open` returns the sprite and fails on a bad file.
- A name that does not exist is an error. A save that fails is an error.
- `createCel` on a frame that has a cel returns that cel.
- `command.NewLayer()` gives the layer an empty image.
- `command.NewFile` returns the sprite (LibreSprite: 1).
- A sprite object stays its own sprite. In LibreSprite each sprite object follows the active sprite.
- A wrong value is an error: a colour that is not a number from 0 to 4294967295, a position that is not a number, `putImageData` with a wrong length, an unknown parameter of a command, a size outside 1 to 65535. `getPixel` outside the image is an error.
- A command with no open sprite is an error. `command.Undo()` returns 0.
- `putPixel` at a negative position does nothing. The LibreSprite binary stops with a memory error.
- `console.log` prints a plain object as JSON. LibreSprite prints `[object Object]`.
- A value that the script returns is printed as the last line.
- A grey-scale or indexed PNG opens as an RGB sprite. An indexed or grey-scale `.ase` file is an error.
- `app.transaction(work)` is in the engine: two scripts of the benchmark baseline and the guide of the LibreSprite MCP server use it.
- `app.version` is the engine's version. `fs.listDir` gives the names in order.
- A new `.ase` file has a palette of one colour. LibreSprite writes its default palette of 32 colours. No pixel of an RGB sprite uses the palette.
- The message of the time limit has no line: QuickJS does not keep the line inside a loop.

## Behaviour that the engine copies

The engine does what the LibreSprite binary does, also where that is not what a reader expects:

- A tool makes the image of the cel as small as its visible pixels, and removes a cel with no visible pixel.
- A step of a tool keeps only the pixels in the rectangle of its points, made larger by the brush. An ellipse with negative positions loses one row or one column for that reason.
- The undo of a tool gives the colour 0 to some fully transparent pixels that had a colour.
- The pressure between two points is one fused multiply-add, as the ARM build of the LibreSprite binary does it. An x86 build of LibreSprite may give another brush size at a point where `size * pressure` ends in .5.
- `command.NewFrame()` on a background layer changes each pixel with the value 0 to black. A PNG of a sprite with a background layer keeps the colour of a background pixel that is not opaque. Only `putPixel` can make such pixels.

## Tool and selection differences

- A name that a tool does not have is an error with the valid names. A value of the wrong type or outside its range is an error. LibreSprite ignores many of these.
- `tool` on `tools.line`, `tools.rectangle`, `tools.ellipse` and `tools.fill` must be absent or the tool of that call. In LibreSprite the value changes the tool.
- A pressure that is not a number is an error. In LibreSprite `[x, y, undefined]` has the pressure 0.
- `selection.lasso`, `polygon` and `magicWand` change the selection of their sprite. In LibreSprite they change the selection of the active sprite.
- `select`, `selectAll` and `deselect` in `app.transaction` go back when the step is undone. In LibreSprite they stay.
- A fill or a magic wand that starts outside the sprite does nothing. In LibreSprite, on a cel that is larger than the sprite, the result comes from memory that the binary did not fill in.
- The same array used for two points of `selection.polygon` works. In LibreSprite it is an error.
- `filled` on `tools.stroke` is read and not used, as in LibreSprite. `pattern` on a brush is read and not used.

## Not in the engine

`tools.curve`, `tools.text`, the tools `spray`, `blur` and `jumble`, a brush from an image, indexed and grey-scale sprites, and the blend modes other than normal. Layer groups are read as LibreSprite reads them: flat, with the group's name in front.
