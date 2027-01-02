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
- A grey-scale or indexed PNG opens as an RGB sprite.
- The images of an indexed or grey-scale `.ase` file are RGBA in a script: `getPixel` gives a colour, and not an index. In LibreSprite it gives the index. `sprite.colorMode` gives the mode of the file in both programs.
- `command.ChangePixelFormat` has the format `rgb` only.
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

## Aseprite files

LibreSprite reads the `.ase` format of 2016. The engine also keeps what later Aseprite versions write, from Aseprite's [published text about the format](https://github.com/aseprite/aseprite/blob/main/docs/ase-file-specs.md). `tests/aseprite_files.rs` has one test for each of these.

- Layer groups: a script sees a flat list with the group's name in front of each layer name, as in LibreSprite. A save writes the groups again. `command.NewLayer` puts the new layer in the group of the active layer. The layers of a hidden group do not show. LibreSprite shows them.
- A name that a script gives to a layer in a group: when it starts with the names of the groups, the file gets the rest of it. Another name goes into the file as it is.
- Slices: a save keeps them. `command.CropSprite` and `command.SpriteSize` move them with the pictures, and `command.NewFrame` moves their later keys.
- The z-index of a cel: a save keeps it, and the pictures show it.
- User data of the sprite, groups, tags and slices, and property maps: a save keeps them.
- The repeat count of a tag and the direction "ping-pong reverse", the names of palette colours, the pixel ratio, the grid and the UUIDs of layers: a save keeps them. A new layer in a file with UUIDs gets one that is made from the sprite, so the same script gives the same file.
- The opacity and the blend mode of a group: a save keeps them, and the pictures do not show them. The result of the run says so.
- A colour profile, a list of external files, a tileset, and a chunk of a type that the engine does not know: a save writes the same bytes.
- The command line of LibreSprite 1.1 does not open a file that has a slice or a tileset. The engine does not change that.
- The exact bounds of a cel (chunk 0x2006) move with the cel. A cel that gets a picture of another size loses them.

The blend mode of a layer:

- The 16 modes that LibreSprite has give its pixels on an opaque backdrop. `tests/libresprite.rs` compares them.
- On a backdrop that is not opaque, the mode counts as much as the backdrop is opaque (the W3C's [Compositing and Blending Level 1](https://www.w3.org/TR/compositing-1/)). Where nothing is below, a layer keeps its colours. LibreSprite mixes them with the black of the empty pixels: a multiply layer is black there.
- Hue and saturation are right for a colour with two equal least parts, such as a grey. LibreSprite gives such a grey a red tint. Aseprite had the same fault and corrected it in 1.3.13 and 1.3.15.1.
- Addition, subtract and divide are in the engine and not in LibreSprite, which shows them as a copy of the layer.
- A mode with a number that the format does not have shows as normal, and a save keeps the number. The result of the run says so.

An indexed sprite:

- A pixel whose colour did not change keeps its index. Another pixel gets the lowest index with its colour, and never the transparent index on a layer with transparency.
- A colour that the palette does not have goes at its end. The engine never moves, changes or removes a palette colour.
- A PNG of an indexed sprite is RGBA and shows the opacity of each layer. LibreSprite writes an indexed PNG, which leaves the opacity out.
- A file with a tilemap layer is an error. So is an indexed file with a palette that changes after the first frame: an RGB or grey-scale file with such a palette opens, and a save keeps the first palette.

## Not in the engine

`tools.curve`, `tools.text`, the tools `spray`, `blur` and `jumble`, a brush from an image, tilemap layers, a new sprite in another mode than RGB, and the opacity and the blend mode of a group in a picture.
