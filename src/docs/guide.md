# How a script runs

- A script is JavaScript. It is the body of an async function: `await` and `return` work at the top level.
- Each run is new. No sprite is open at the start, and nothing stays open after the run.
- Open a file with `app.open(path)`, or make a sprite with `const sprite = command.NewFile({width: 16, height: 16})`.
- Save before the script ends: `sprite.save()` for a sprite from a file, `sprite.saveAs(path)` for a new sprite.
- Give each path in full (an absolute path). The engine reads and writes PNG files and `.ase` files.
- A colour is one number in each sprite: `app.pixelColor.rgba(red, green, blue, alpha)`. An indexed or grey-scale `.ase` file has the same colours in a script, and a save keeps its colour mode.
- `console.log(...)` prints. The result of the run is the printed text, then one picture for each sprite that the script saved.
- When a save changes a file that was there before the run, the result gives the number of changed pixels and their place, and a second picture of that area: before, now, and the changed pixels in magenta.
- An error stops the script. The message gives the line, the column, the source line and the cause.
- A name that an object does not have is an error, and the message lists the names that exist.
- A run has a time limit (60 seconds unless the server says another number).

# The common recipes

Make a sprite, draw, save:

```js
const col = app.pixelColor;
command.NewFile({width: 16, height: 16});
const sprite = app.activeSprite;
const image = app.activeImage;
for (let x = 2; x < 14; x++) image.putPixel(x, 8, col.rgba(255, 0, 0, 255));
sprite.saveAs('/full/path/line.png');
```

Draw with the tools (lines, shapes, fills), in the positions of the sprite:

```js
const col = app.pixelColor;
command.NewFile({width: 32, height: 32});
const sprite = app.activeSprite;
tools.ellipse({x1: 4, y1: 4, x2: 27, y2: 27, filled: true, color: col.rgba(190, 60, 70, 255)});
tools.stroke({points: [[8, 20], [16, 24], [24, 20]], color: col.rgba(20, 24, 36, 255), brush: {size: 2}});
tools.fill({x: 0, y: 0, color: col.rgba(64, 98, 206, 255)});   // each pixel that touches (0, 0) and has its colour
sprite.saveAs('/full/path/face.png');
```

A tool makes the image of the cel as small as its visible pixels: read `cel.x` and `cel.y` again after a tool.

Open a file, change it, save it:

```js
const sprite = app.open('/full/path/icon.png');
const image = app.activeImage;
image.putPixel(0, 0, app.pixelColor.rgba(0, 0, 0, 255));
sprite.save();
```

Read and write all pixels at once (fast for a large picture): 4 bytes for each pixel (red, green, blue, alpha), row by row from the top.

```js
const sprite = app.open('/full/path/icon.png');
const image = app.activeImage;
const data = image.getImageData();          // a Uint8Array copy
for (let i = 0; i < data.length; i += 4) data[i] = 255 - data[i];
image.putImageData(data);
sprite.saveAs('/full/path/icon-inverted.png', true);   // true: a copy, the sprite keeps its file
```

Look at the pixels as text, with no picture:

```js
console.log(app.open('/full/path/icon.png').grid());
```

One layer: `sprite.grid({layer: 1})`. The image of one cel: `cel.image.grid()`.

Layers:

```js
command.NewFile({width: 16, height: 16});
const sprite = app.activeSprite;
sprite.layer(0).name = 'base';
command.NewLayer({name: 'ink'});            // the new layer is the active layer, and it has an empty image
app.activeImage.putPixel(3, 3, app.pixelColor.rgba(0, 0, 0, 255));
sprite.saveAs('/full/path/art.ase');        // the layers stay in an .ase file
sprite.saveAs('/full/path/art.png', true);  // a PNG has the visible layers as one picture
```

# What differs from LibreSprite

- `app.open(path)` returns the sprite. A file that is missing or damaged is an error.
- A name that does not exist is an error, not `undefined`.
- `command.NewLayer()` gives the layer an empty image. `createCel(frame)` on a frame that has a cel returns that cel.
- A write outside an image does nothing. A read outside an image is an error.
- The commands are `NewFile`, `NewLayer`, `NewFrame`, `CropSprite`, `SpriteSize`, `ChangePixelFormat` and `Undo`.
- A tool of `tools` or a selection call that gets a name or a value that it does not have gives an error.
- `tools.curve`, `tools.text`, the tools `spray`, `blur` and `jumble`, and a brush from an image are not in the engine.
- There are no windows, no palette object, and no file types other than PNG and `.ase`. A new sprite is RGB.
- `///permission` lines are not necessary: `fs` reads and writes files. A server can have a list of folders: a path outside them is an error that names the folders.

`app.check(rules)` proves a sprite before the save: its size, its colours, its alpha, the areas that must not change, its layer names. See `reference`, section `Rules`.

More: `get_docs` with topic `reference` (every object and call; `section` gives one part) or `examples`.
