# Examples

Each example is a complete script. Replace `/work` with a full path.

## A sprite from rows of text

```js
const col = app.pixelColor;
const key = {k: col.rgba(20, 24, 36, 255), r: col.rgba(190, 60, 70, 255)};
const rows = [
  '.kkk.',
  'krrrk',
  'krrrk',
  '.kkk.',
];
command.NewFile({width: rows[0].length, height: rows.length});
const image = app.activeImage;
rows.forEach((row, y) => {
  for (let x = 0; x < row.length; x++) if (row[x] !== '.') image.putPixel(x, y, key[row[x]]);
});
app.activeSprite.saveAs('/work/gem.png');
```

## Change one colour to another

```js
const col = app.pixelColor;
const sprite = app.open('/work/icon.png');
const image = app.activeImage;
const from = col.rgba(190, 60, 70, 255), to = col.rgba(64, 98, 206, 255);
let count = 0;
for (let y = 0; y < image.height; y++) for (let x = 0; x < image.width; x++) {
  if (image.getPixel(x, y) === from) { image.putPixel(x, y, to); count++; }
}
sprite.save();
console.log(count + ' pixels changed');
```

## Shapes, a stroke with pressure, and an eraser

```js
const col = app.pixelColor;
const ink = col.rgba(20, 24, 36, 255), wood = col.rgba(150, 100, 60, 255);
command.NewFile({width: 48, height: 32});
const sprite = app.activeSprite;
// A filled shape through points, then its outline on a second layer.
const shape = [[6, 10], [24, 4], [42, 10], [40, 26], [8, 26]];
tools.stroke({tool: 'contour', points: shape, color: wood});
command.NewLayer({name: 'ink'});
tools.stroke({points: shape.concat([shape[0]]), color: ink});
// The third number of a point is the pressure: the brush is thin at the ends.
tools.stroke({points: [[10, 18, 0.2], [24, 14, 1], [38, 18, 0.2]], color: ink, brush: {type: 'circle', size: 4}});
tools.stroke({tool: 'eraser', layer: 0, points: [[24, 22]], brush: {type: 'circle', size: 5}});
sprite.saveAs('/work/plank.ase');
sprite.saveAs('/work/plank.png', true);
```

## Change one area with a selection

```js
const col = app.pixelColor;
const sprite = app.open('/work/icon.png');
const selection = sprite.selection;
selection.magicWand(2, 2, {tolerance: 0, contiguous: false});   // each pixel with the colour of (2, 2)
selection.polygon([[0, 0], [7, 0], [0, 7]], {mode: 'subtract'}); // but not in this triangle
// The selection limits the tool: only selected pixels change.
tools.rectangle({x1: 0, y1: 0, x2: sprite.width - 1, y2: sprite.height - 1, filled: true, color: col.rgba(64, 98, 206, 255)});
selection.deselect();
console.log('selection: ' + JSON.stringify(selection.bounds));
sprite.saveAs('/work/icon-blue.png', true);
```

## Cut one cell from a sheet

```js
const sheet = app.open('/work/sheet.png');
sheet.selection.select(32, 16, 16, 16);      // x, y, width, height
command.CropSprite();
sheet.saveAs('/work/cell.png', true);        // a copy: sheet.png does not change
```

## Make a picture larger with sharp pixels

```js
const sprite = app.open('/work/icon.png');
command.SpriteSize({width: sprite.width * 4, height: sprite.height * 4});
sprite.saveAs('/work/icon-4x.png', true);
```

## Put two pictures in one

```js
const a = app.open('/work/a.png');
const data = app.activeImage.getImageData(), w = a.width, h = a.height;
const b = app.open('/work/b.png');
const other = app.activeImage.getImageData();
command.NewFile({width: w + b.width, height: Math.max(h, b.height)});
const out = app.activeImage, col = app.pixelColor;
for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
  const i = (y * w + x) * 4;
  out.putPixel(x, y, col.rgba(data[i], data[i + 1], data[i + 2], data[i + 3]));
}
for (let y = 0; y < b.height; y++) for (let x = 0; x < b.width; x++) {
  const i = (y * b.width + x) * 4;
  out.putPixel(w + x, y, col.rgba(other[i], other[i + 1], other[i + 2], other[i + 3]));
}
app.activeSprite.saveAs('/work/both.png');
```

## Frames of an animation

```js
const col = app.pixelColor;
command.NewFile({width: 8, height: 8});
const sprite = app.activeSprite;
app.activeImage.putPixel(1, 4, col.rgba(250, 206, 110, 255));
for (let f = 1; f < 4; f++) {
  command.NewFrame();                        // a copy of the frame before it
  app.activeImage.clear();
  app.activeImage.putPixel(1 + f * 2, 4, col.rgba(250, 206, 110, 255));
}
sprite.saveAs('/work/dot.ase');              // one file with 4 frames
sprite.saveAs('/work/dot.png', true);        // dot1.png to dot4.png
```

## Read a layered file

```js
const sprite = app.open('/work/art.ase');
for (const layer of sprite.layers) {
  const cel = layer.cel(0);
  console.log(layer.name, layer.isVisible, cel ? cel.x + ',' + cel.y + ' ' + cel.image.width + 'x' + cel.image.height : 'empty');
}
console.log(sprite.grid({layer: 0}));
```

## Prove a change before the save

```js
const sheet = app.open('/work/sheet.png');
app.activeImage.putPixel(40, 20, app.pixelColor.rgba(255, 255, 255, 255));   // in the cell at column 2, row 1
const report = app.check({rules: [
  {rule: 'unchanged', base: '/work/sheet.png', except: [{cell: [2, 1], size: [16, 16]}]},
  {rule: 'size', cell: [16, 16]},
]});
if (!report.pass) throw new Error(JSON.stringify(report.files[0].results));
console.log(report.rules + ' rules pass');
sheet.saveAs('/work/sheet-new.png', true);
```

## Files

```js
await fs.writeFile('/work/notes/palette.json', JSON.stringify({ink: '#141824'}));
const text = await fs.readFile('/work/notes/palette.json');
console.log(JSON.parse(text).ink);
for (const entry of await fs.listDir('/work')) console.log(entry.name, entry.size);
```
