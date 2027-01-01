// Change the potion (the first 32x32 cell) from red to green. The other icons must not change.
const col = app.pixelColor;
const hex = (h) => col.rgba(parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16), 255);
const swap = new Map([['#7a1f46', '#1f5a46'], ['#c23a4b', '#3aa35b'], ['#ee6b55', '#7fd66a'], ['#ffb27a', '#d6f5a0']]
  .map(([from, to]) => [hex(from), hex(to)]));
const sprite = app.open('/work/icons.png');
const image = app.activeImage;
let count = 0;
for (let y = 0; y < 32; y++) for (let x = 0; x < 32; x++) {
  const to = swap.get(image.getPixel(x, y));
  if (to !== undefined) { image.putPixel(x, y, to); count++; }
}
const report = app.check({rules: [{rule: 'unchanged', base: '/work/icons.png', except: [{cell: [0, 0], size: [32, 32]}]}]});
if (!report.pass) throw new Error(JSON.stringify(report.files[0].results));
sprite.save();
console.log(count + ' pixels changed');
