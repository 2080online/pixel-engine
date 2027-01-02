# app

- `app.open(path)`: opens a PNG file or an `.ase` file and returns the Sprite. It becomes the active sprite. A PNG with no transparency opens with one layer named `Background`. Error: the file is missing, damaged, or of another type.
- `app.activeSprite`, `app.activeDocument`: the Sprite that was opened or made last, or `null`. Both are the same object.
- `app.activeImage`: the Image of the active layer at the active frame, or `null`.
- `app.activeLayerNumber`, `app.activeFrameNumber`: numbers from 0. A new sprite and an opened file start at 0 and 0. `command.NewLayer` and `command.NewFrame` change them. Read-only.
- `app.pixelColor.rgba(red, green, blue, alpha)`: a colour as one number. Each part is from 0 to 255. `alpha` is 255 when it is left out.
- `app.pixelColor.rgbaR(colour)`, `rgbaG`, `rgbaB`, `rgbaA`: one part of a colour.
- `app.transaction(work)`: runs the function `work`. Its changes are one undo step. An error in `work` puts the changes back.
- `app.check(rules)`: proves that a sprite keeps rules, and returns a report. It changes nothing. See the section Rules.
- `app.version`, `app.platform`: text.

# Sprite

- `width`, `height`: the size in pixels. A write changes the canvas only: the images stay as they are.
- `filename`: the path of the file, or a name such as `Sprite-0001` for a new sprite. Read-only.
- `layerCount`, `totalFrames`: numbers. `colorMode`: `ColorMode.RGB`, or `ColorMode.INDEXED` or `ColorMode.GRAYSCALE` for an `.ase` file of that type. Read-only. The images are RGBA in each mode.
- An indexed sprite: a save finds the palette index of each colour. A colour that is not in the palette goes at its end, and the result names it. Error: the palette has 256 colours and the sprite has one more. A grey-scale sprite: a colour that is not a grey is an error.
- `layers`: an array of each Layer, the bottom layer first. `frames`: an array of `{number, duration}` (milliseconds). Read-only.
- `layer(i)`: the Layer at number `i` from 0 (0 is the bottom layer), or `null`.
- `selection`: the Selection of the sprite.
- `save()`: writes the sprite to its file. Error: the sprite has no file.
- `saveAs(path)`: writes the sprite to `path`, and the sprite then belongs to that file. `saveAs(path, true)`: writes a copy, and the sprite keeps its file. The file type comes from the end of the name: `.png` or `.ase`.
- A PNG has the visible layers as one picture. A sprite with more than one frame gives one PNG for each frame: `walk.png` gives `walk1.png`, `walk2.png`; a number at the end of the name is the number of the first file (`walk_08.png` gives `walk_08.png`, `walk_09.png`).
- A sprite with a visible `Background` layer gives a PNG with no transparency.
- `close()`: closes the sprite. The sprite that was active before becomes active.
- `grid(area)`: the pixels as text, one character for each pixel, then a legend with the colour of each character. `area` is optional: `{x, y, width, height, layer, frame}`. Without `layer`, the grid shows the visible layers together. Limits: 256 pixels in a row and 16,384 pixels in all.

# Layer

- `name`: text. `isVisible`: `true` or `false`. Both can be written.
- `cel(frame)`: the Cel at a frame from 0, or `null` when the layer is empty at that frame.
- `createCel(frame)`: makes an empty Cel of the sprite's size and returns it. A frame that has a cel keeps it, and the call returns that cel.

# Cel

- `x`, `y`: the position of the image in the sprite. Both can be written. `setPosition(x, y)` writes both.
- `image`: the Image of the cel. The image can be smaller or larger than the sprite.

# Image

- `width`, `height`: the size in pixels. `format`: 0 (RGB). `stride`: the bytes of one row (`width * 4`). Read-only.
- `getPixel(x, y)`: the colour at a pixel. Error: the position is outside the image.
- `putPixel(x, y, colour)`: sets one pixel. A position outside the image does nothing. The colour replaces the pixel: it does not mix.
- `clear()`: makes each pixel transparent. `clear(colour)`: sets each pixel to the colour.
- `getImageData()`: a `Uint8Array` copy of the pixels: 4 bytes for each pixel (red, green, blue, alpha), row by row from the top.
- `putImageData(data)`: replaces the pixels. `data` is a `Uint8Array` of `width * height * 4` bytes.
- `grid(area)`: the pixels of this image as text, as `sprite.grid()` gives them. `area` is optional: `{x, y, width, height}`, in the image. The layer's opacity and visibility do not change the grid.
- Positions are in the image, not in the sprite: add `cel.x` and `cel.y` for the place in the sprite.

# Selection

- `sprite.selection.select(x, y, width, height)`: selects a rectangle. It replaces the selection before it.
- `selectAll()`, `deselect()`.
- `lasso(points, {mode})`: selects the area inside a line through the points and back to the first point. `points` is an array of `[x, y]`.
- `polygon(points, {mode})`: selects a polygon with 3 corners or more. Two equal points one after the other end the polygon there.
- `magicWand(x, y, {mode, tolerance, contiguous, layer, frame})`: selects the pixels that have the colour of the pixel at (x, y) and touch it. `tolerance` (0 to 255, usually 0) also takes colours that are near. `contiguous: false` takes each pixel of that colour in the sprite. It reads the active layer, or `layer`.
- `mode`: `'replace'` (the usual value), `'add'` or `'subtract'`.
- `bounds`: `{x, y, width, height}`, or `null` when nothing is selected.
- The selection limits each call of `tools`: a tool changes selected pixels only. It is also the area for `command.CropSprite()`. It does not limit `putPixel`.
- `lasso`, `polygon` and `magicWand` select pixels of the sprite only. Each selection call is one undo step.

# command

Each command takes one object with named values and returns 1, or 0 when it did nothing; `NewFile` returns the Sprite. The other commands of LibreSprite are not in the engine.

- `command.NewFile({width, height, background})`: makes a sprite with one layer and returns the Sprite. It becomes the active sprite. `background` is `'transparent'` (the default), `'white'` or `'black'`.
- `command.NewLayer({name, top})`: adds a layer above the active layer, or at the top with `top: true`. The new layer becomes the active layer and has an empty image at the active frame. Without `name` the layer is `Layer N`.
- `command.NewFrame()`: adds a frame after the active frame with a copy of each image of the active frame. The new frame becomes the active frame.
- `command.CropSprite()`: makes the sprite as large as the selection. Returns 0 when nothing is selected.
- `command.SpriteSize({width, height})`: changes the size of the sprite and of each image, with the nearest neighbour. A side that is left out stays.
- `command.ChangePixelFormat({format: 'rgb'})`: the next save of an indexed or grey-scale sprite is an RGB file. Returns 0 when the sprite is RGB. There is no change to another format.
- `command.Undo()`: puts the last step back. A pixel write, a tool call, a new layer, a new frame, a new cel and a selection are each one step. Returns 0 when there is no step.

# fs

Each call returns a Promise: use `await`.

- `fs.readFile(path)`: the text of a file. `fs.readFile(path, {encoding: 'binary'})`: a `Uint8Array`. `{encoding: 'base64'}`: base64 text.
- `fs.writeFile(path, content)`: writes text or a `Uint8Array`, and makes the folders of the path. With `{encoding: 'base64'}` the text is base64. Returns the number of bytes.
- `fs.stat(path)`: `{path, size, isFile, isDirectory, lastModified}` (`lastModified` in seconds).
- `fs.listDir(path)`: an array of `{name, isFile, isDirectory, size, lastModified}`, in the order of the names.
- `fs.copyFile(from, to)`: copies a file and makes the folders of `to`. `fs.copyFile(from, to, true)` adds to the end of `to`. Returns the number of bytes.
- `fs.deleteFile(path)`: deletes a file or an empty folder. Returns `{deleted: true, path}`.

# console

- `console.log(...values)`: prints the values on one line, with a space between them. An array prints as its values with commas, and a plain object prints as JSON.
- `console.assert(condition, ...values)`: prints `Assertion failed:` and the values when the condition is false. The script continues. To stop a script, use `throw new Error(text)`.
- A value that the script returns is printed as the last line.

# tools

The drawing tools of LibreSprite. Each call takes one object with named values and is one undo step.

- `tools.stroke({tool, points})`: a stroke through `points`, an array of `[x, y]` or `[x, y, pressure]`. `tool`:
  - `'pencil'` (the usual value): a line from each point to the next.
  - `'eraser'`: makes the pixels transparent. On a background layer it paints black.
  - `'contour'`: the closed shape through the points, with its inside filled.
- `tools.line({x1, y1, x2, y2})`: a line between two points.
- `tools.rectangle({x1, y1, x2, y2, filled})`: a rectangle with these two corners. `filled: true` fills it.
- `tools.ellipse({x1, y1, x2, y2, filled})`: the ellipse inside that rectangle.
- `tools.fill({x, y, tolerance, contiguous})`: the paint bucket. It fills the pixels that have the colour of the pixel at (x, y) and touch it. `tolerance` (0 to 255, usually 0) also takes colours that are near. `contiguous: false` fills each pixel of that colour in the sprite.

Values that each tool takes:

- `color`: a colour from `app.pixelColor.rgba`. Without it the colour is white.
- `opacity`: 0 to 255, usually 255. A smaller number, or a colour with an alpha below 255, mixes the colour with the pixel below it.
- `brush: {type, size, angle}`: `type` is `'circle'`, `'square'` or `'line'`; `size` is from 1 to 256; `angle` is from 0 to 359 and turns a square or a line. Without `brush` the brush is one pixel, and 8 pixels for the eraser. `tools.fill` has no brush.
- The pressure of a point (0 to 1) makes the brush smaller at that point: the size is `size * pressure`, and 1 or more.
- `layer`, `frame`: where the tool draws, as numbers from 0. Without them it draws on the active layer and the active frame. The active layer does not change.
- `ink`: `'paint'` (the usual value), `'paint_copy'` (the colour replaces the pixel and does not mix), `'paint_lock_alpha'` (the alpha of each pixel stays), `'eraser'`, `'paint_fg'`, `'paint_bg'` (paints black), `'replace_fg_with_bg'` (pixels of `color` become black), `'replace_bg_with_fg'` (black pixels become `color`).

What a tool does to the cel:

- Positions are in the sprite. The parts of a shape that are outside the sprite are not drawn.
- The layer must be visible. A layer with no cel at the frame gets one.
- After the call the image of the cel is as small as its visible pixels: `cel.x`, `cel.y`, `image.width` and `image.height` can change. A cel with no visible pixel is removed, and `layer.cel(frame)` is then `null`. A background layer keeps its image.
- The selection limits the tool: only selected pixels change.

Not in the engine: `tools.curve`, `tools.text`, the tools `spray`, `blur` and `jumble`, and a brush from an image.

# Rules

`app.check(rules)` and the command `pixel-engine check rules.json` read the same rules.

```
const report = app.check({rules: [
  {rule: 'size', cell: [16, 16]},
  {rule: 'colours', max: 12, from: '/full/path/palette.png'},
  {rule: 'alpha'},
  {rule: 'unchanged', base: '/full/path/sheet.png', except: [{cell: [3, 1], size: [16, 16]}]},
]});
```

- With no `file`, the rules are about the active sprite as it is now, saved or not. With `file: path`, they are about that file. `frame: n` gives a frame other than 0. A list of such objects checks more than one file.
- A check looks at the flat picture: the visible layers together. Two fully transparent pixels are the same pixel.
- `{rule: 'size', width, height, cell: [w, h]}`: the exact width, the exact height, or a size that is a whole number of cells. Give one or more of the three.
- `{rule: 'colours', min, max, only: ['#rrggbb', '#rrggbbaa'], from: path, area}`: the number of colours, and the colours that are permitted. `from` permits the colours of another file. `only` and `from` together permit the colours of both. A fully transparent pixel has no colour.
- `{rule: 'alpha', area}`: each pixel is fully opaque or fully transparent.
- `{rule: 'unchanged', base: path, except: [area, ...]}`: each pixel outside the areas is the same as in the file `base`.
- `{rule: 'layers', names: [...]}`: the layer names from bottom to top.
- An area is `{x, y, width, height}`, or one cell of a sheet: `{cell: [column, row], size: [width, height]}`, counted from 0.
- Each rule can have `name: text` for the report.
- The report: `{pass, failed, rules, files: [{file, pass, results: [{rule, name, pass, problem}]}]}`. `problem` is `null` or a text with the first pixels that fail.
- A rule that fails is not an error: read `report.pass`. A rule that is written wrong (a rule or a key that does not exist) is an error, and nothing is judged.

# Errors

- Each error gives the place and the cause:

```
Error at line 3, column 11: TypeError: app has no property "activeSprit". It has: open, activeSprite, ...
  3 | const s = app.activeSprit;
```

- A Promise that fails is an error also when the script did not `await` it.
- A run stops at its time limit. The usual cause is a loop that does not end.
- After an error, the files that the script saved before the error stay as they are.
