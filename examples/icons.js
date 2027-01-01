// Three 32x32 icons on one sheet: a potion, a gem and a key. Light from the top left.
const col = app.pixelColor;
const hex = (h) => col.rgba(parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16), 255);
const P = {
  line: hex('#2a1f3d'),
  glassD: hex('#4e7f9a'), glass: hex('#8fc4cf'), glassL: hex('#d8f0f0'),
  redD: hex('#7a1f46'), red: hex('#c23a4b'), redL: hex('#ee6b55'), redH: hex('#ffb27a'),
  corkD: hex('#6b4226'), cork: hex('#a86a3a'), corkL: hex('#d9a05b'),
  blueD: hex('#1f3a78'), blue: hex('#2f6fc4'), blueL: hex('#57b3e8'), blueH: hex('#c6f1ff'),
  goldD: hex('#8a5a1c'), gold: hex('#d99a2b'), goldL: hex('#ffd75e'), goldH: hex('#fff4b8'),
};
const OUT = '/work/icons.png';
const sprite = command.NewFile({width: 96, height: 32});
const shape = (ox, points, color) => tools.stroke({tool: 'contour', points: points.map(([x, y]) => [x + ox, y]), color});
const path = (ox, points, color) => tools.stroke({points: points.map(([x, y]) => [x + ox, y]), color});
const dots = (ox, points, color) => points.forEach(([x, y]) => tools.stroke({points: [[x + ox, y]], color}));

// Potion
{
  const ox = 0;
  const body = [[12, 11], [19, 11], [22, 13], [24, 16], [24, 23], [22, 26], [19, 28], [12, 28], [9, 26], [7, 23], [7, 16], [9, 13]];
  shape(ox, body, P.line);
  shape(ox, [[13, 5], [18, 5], [18, 11], [13, 11]], P.line);      // neck
  shape(ox, [[12, 4], [19, 4], [19, 6], [12, 6]], P.line);        // lip
  shape(ox, [[13, 1], [18, 1], [18, 4], [13, 4]], P.line);        // cork
  shape(ox, [[14, 2], [17, 2], [17, 3], [14, 3]], P.cork);
  path(ox, [[14, 2], [15, 2]], P.corkL);
  path(ox, [[17, 3], [17, 3]], P.corkD);
  path(ox, [[13, 5], [18, 5]], P.glassL);                         // lip
  shape(ox, [[14, 6], [17, 6], [17, 11], [14, 11]], P.glass);     // neck glass
  path(ox, [[17, 7], [17, 11]], P.glassD);
  path(ox, [[14, 7], [14, 10]], P.glassL);
  const inner = [[12, 12], [19, 12], [21, 14], [23, 16], [23, 23], [21, 25], [19, 27], [12, 27], [10, 25], [8, 23], [8, 16], [10, 14]];
  shape(ox, inner, P.glass);
  shape(ox, [[8, 18], [23, 18], [23, 23], [21, 25], [19, 27], [12, 27], [10, 25], [8, 23]], P.red);   // liquid
  path(ox, [[9, 18], [22, 18]], P.redL);                          // liquid surface
  shape(ox, [[19, 20], [23, 19], [23, 23], [21, 25], [19, 27], [15, 27], [19, 25], [21, 23]], P.redD); // shadow side
  path(ox, [[9, 20], [9, 22], [10, 24]], P.redL);                 // lit side
  dots(ox, [[12, 22], [15, 24], [13, 25]], P.redH);               // bubbles
  path(ox, [[21, 14], [22, 16], [22, 17]], P.glassD);             // glass shadow
  path(ox, [[10, 15], [11, 13], [12, 13]], P.glassL);             // glass highlight
  dots(ox, [[10, 16]], P.glassL);
}

// Gem
{
  const ox = 32;
  shape(ox, [[10, 5], [21, 5], [27, 12], [16, 27], [15, 27], [4, 12]], P.line);
  shape(ox, [[11, 6], [20, 6], [25, 12], [6, 12]], P.blueL);                 // crown
  shape(ox, [[11, 6], [13, 6], [11, 12], [6, 12]], P.blueH);                 // crown, lit facet
  shape(ox, [[18, 6], [20, 6], [25, 12], [20, 12]], P.blue);                 // crown, shadow facet
  shape(ox, [[6, 13], [25, 13], [16, 26], [15, 26]], P.blue);                // pavilion
  shape(ox, [[6, 13], [11, 13], [15, 25]], P.blueL);                         // pavilion, lit facet
  shape(ox, [[20, 13], [25, 13], [16, 25]], P.blueD);                        // pavilion, shadow facet
  path(ox, [[6, 12], [25, 12]], P.blueD);                                    // girdle
  dots(ox, [[13, 8], [14, 7], [8, 14]], P.blueH);
  dots(ox, [[28, 6], [3, 22]], P.blueH);                                     // sparkles
  path(ox, [[28, 5], [28, 7]], P.blueH); path(ox, [[27, 6], [29, 6]], P.blueH);
}

// Key
{
  const ox = 64;
  const ring = [[13, 3], [18, 3], [21, 6], [21, 11], [18, 14], [13, 14], [10, 11], [10, 6]];
  shape(ox, ring, P.line);
  shape(ox, [[14, 13], [17, 13], [17, 29], [14, 29]], P.line);               // shaft
  shape(ox, [[17, 21], [22, 21], [22, 24], [17, 24]], P.line);               // teeth
  shape(ox, [[17, 25], [21, 25], [21, 28], [17, 28]], P.line);
  shape(ox, [[13, 4], [18, 4], [20, 6], [20, 11], [18, 13], [13, 13], [11, 11], [11, 6]], P.gold);
  shape(ox, [[14, 7], [17, 7], [17, 10], [14, 10]], P.line);                 // hole
  path(ox, [[15, 14], [15, 28]], P.gold); path(ox, [[16, 14], [16, 28]], P.goldD);
  path(ox, [[18, 22], [21, 22]], P.gold); path(ox, [[18, 23], [21, 23]], P.goldD);
  path(ox, [[18, 26], [20, 26]], P.gold); path(ox, [[18, 27], [20, 27]], P.goldD);
  path(ox, [[11, 7], [11, 10]], P.goldL); path(ox, [[12, 5], [13, 4], [17, 4]], P.goldL);
  path(ox, [[20, 7], [20, 11], [18, 13], [14, 13]], P.goldD);
  dots(ox, [[12, 6], [13, 5]], P.goldH);
  path(ox, [[15, 15], [15, 19]], P.goldL);
}
sprite.saveAs(OUT);
