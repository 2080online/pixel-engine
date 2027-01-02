// pixel-engine: this file follows the script API of LibreSprite, `src/app/script` (GPL-2.0-only).
// Aseprite    | Copyright (C) 2001-2016 David Capello
// LibreSprite | Copyright (C) 2021-2026 LibreSprite contributors
// Changed: translated to JavaScript and changed for pixel-engine, 2026-12. See NOTICE.md.
// SPDX-License-Identifier: GPL-2.0-only

// The script API of the engine: the objects that a script sees, on the native functions of host.rs.
//
// Rules of this file:
// - An engine object has no state of its own. It holds numbers (sprite, layer, frame) and asks the host.
// - A read or a write of a name that an engine object does not have is an error with the valid names.
//   The last object of each prototype chain is a Proxy, so only a miss pays for the check.
// - A script cannot make an engine object with `new`.
(function (H) {
  'use strict';

  var hasOwn = Object.prototype.hasOwnProperty;
  var KEY = {};

  // --- Messages ------------------------------------------------------------------------------------

  function describe(v) {
    if (v === undefined) return 'undefined';
    if (v === null) return 'null';
    if (typeof v === 'string') return JSON.stringify(v.length > 40 ? v.slice(0, 40) + '...' : v);
    if (typeof v === 'number' || typeof v === 'boolean' || typeof v === 'bigint') return String(v);
    if (typeof v === 'function') return 'a function';
    if (Array.isArray(v)) return 'an array';
    return 'an object';
  }

  // What console.log prints for one value: String(value), as today's server. An object that String() shows
  // as "[object Object]" prints as JSON.
  function show(v) {
    if (typeof v === 'string') return v;
    if (v === null || typeof v !== 'object') return String(v);
    var text;
    try { text = String(v); } catch (e) { text = '[object Object]'; }
    if (v instanceof Error || text.indexOf('[object ') < 0) return text;
    try {
      var json = JSON.stringify(v);
      var plain = Array.isArray(v) || Object.getPrototypeOf(v) === Object.prototype || Object.getPrototypeOf(v) === null;
      if (json !== undefined && (plain || json !== '{}')) return json;
    } catch (e) { /* A cycle: keep the short text. */ }
    return text;
  }

  // Names that LibreSprite has and the engine does not. The error says why.
  var NO_WINDOW = 'the engine has no windows';
  var GREY = 'a colour is red, green, blue and alpha in each sprite, a grey-scale one too. Use rgba(v, v, v, alpha)';
  var PALETTE = 'draw with rgba colours. A save to an indexed file finds the index of each colour, and adds a new colour to the palette';
  var GONE = {
    app: {
      launch: 'the engine starts no other program',
      createDialog: NO_WINDOW,
      listFonts: 'the engine has no text tool',
      yield: 'the engine has no window to draw again',
      critical: 'the engine has one script at a time',
      documentation: 'the tool get_docs has the documentation',
      isHeadless: 'the engine never has a window',
      command: 'use the global object `command`',
      tools: 'use the global object `tools`',
    },
    pixelColor: {
      graya: GREY,
      grayaV: GREY,
      grayaA: GREY,
    },
    Sprite: {
      palette: PALETTE,
      loadPalette: PALETTE,
      crop: 'in LibreSprite it does nothing. Use sprite.selection.select(x, y, width, height), then command.CropSprite()',
      resize: 'set sprite.width and sprite.height for the canvas, or use command.SpriteSize({width, height}) for the pictures too',
      commit: 'each change is an undo step with no call',
    },
    tools: {
      curve: 'the engine has the tools stroke, line, rectangle, ellipse and fill',
      text: 'the engine has no text tool',
    },
    fs: {
      getCurrentPath: 'a script gives each path in full',
      getExecutablePath: 'a script gives each path in full',
      getCachePath: 'a script gives each path in full',
      shareFile: 'the engine starts no other program',
    },
  };

  function memberNames(o) {
    var names = [];
    for (var p = o; p && p !== Object.prototype; p = Object.getPrototypeOf(p)) {
      Object.getOwnPropertyNames(p).forEach(function (name) {
        if (name !== 'constructor' && name !== 'toString' && names.indexOf(name) < 0) names.push(name);
      });
    }
    return names;
  }

  function missing(kind, o, k) {
    k = String(k);
    if (GONE[kind] && hasOwn.call(GONE[kind], k))
      return new TypeError(kind + '.' + k + ' is not in the engine: ' + GONE[kind][k] + '.');
    var tail = kind === 'command' ? ' The other commands of LibreSprite are not in the engine.' : '';
    return new TypeError(kind + ' has no property "' + k + '". It has: ' + memberNames(o).join(', ') + '.' + tail);
  }

  function readOnly(kind, name, hint) {
    return new TypeError(kind + '.' + name + ' is read-only' + (hint ? ': ' + hint : '') + '.');
  }

  // The last object of a prototype chain: a read or a write gets here only when no object has the name.
  function trap(kind) {
    return new Proxy(Object.create(null), {
      get: function (target, k, receiver) {
        // `await object` reads `then`, and JSON.stringify reads `toJSON`.
        if (typeof k === 'symbol' || k === 'then' || k === 'toJSON') return undefined;
        if (k in Object.prototype) return Reflect.get(Object.prototype, k, receiver);
        throw missing(kind, receiver, k);
      },
      set: function (target, k, value, receiver) {
        throw missing(kind, receiver, k);
      },
    });
  }

  function single(kind, o) {
    Object.setPrototypeOf(o, trap(kind));
    return Object.freeze(o);
  }

  function strictClass(kind, Class) {
    Object.setPrototypeOf(Class.prototype, trap(kind));
    Object.freeze(Class.prototype);
  }

  function made(kind, key) {
    if (key !== KEY) throw new TypeError('A script cannot make a ' + kind + ' with `new`. The engine gives it: see get_docs.');
  }

  // --- Values from a script --------------------------------------------------------------------------

  function int(call, what, v) {
    if (typeof v !== 'number' || v !== v || v === Infinity || v === -Infinity)
      throw new TypeError(call + ': ' + what + ' must be a number, and it is ' + describe(v) + '.');
    return Math.trunc(v);
  }

  function str(call, what, v) {
    if (typeof v !== 'string') throw new TypeError(call + ': ' + what + ' must be a string, and it is ' + describe(v) + '.');
    return v;
  }

  // The named values of a command. A name that the command does not have is an error.
  function options(call, given, allowed) {
    if (given === undefined || given === null) return {};
    if (typeof given !== 'object' || Array.isArray(given))
      throw new TypeError(call + ' takes one object with named values, and it got ' + describe(given) + '.');
    Object.keys(given).forEach(function (k) {
      if (allowed.indexOf(k) < 0)
        throw new TypeError(call + ' has no parameter "' + k + '". It has: ' + allowed.join(', ') + '.');
    });
    return given;
  }

  // LibreSprite reads a parameter as text and takes the whole number at its start.
  function whole(call, name, v) {
    var n = typeof v === 'number' ? Math.trunc(v) : parseInt(String(v), 10);
    if (n !== n || n === Infinity || n === -Infinity)
      throw new TypeError(call + ': ' + name + ' must be a number, and it is ' + describe(v) + '.');
    return n;
  }

  function bytesOf(call, v) {
    if (v instanceof Uint8Array) return v;
    if (ArrayBuffer.isView(v)) return new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
    if (v instanceof ArrayBuffer) return new Uint8Array(v);
    return null;
  }

  // --- Engine objects --------------------------------------------------------------------------------
  // One object for each sprite, layer, cel and image, so that `===` works.

  var sprites = new Map(), layers = new Map(), cels = new Map(), images = new Map(), selections = new Map();
  var LAYERS = 2097152, FRAMES = 65536;

  function spriteOf(d) {
    var o = sprites.get(d);
    if (!o) sprites.set(d, o = new Sprite(KEY, d));
    return o;
  }
  function layerOf(d, u) {
    var key = d * LAYERS + u, o = layers.get(key);
    if (!o) layers.set(key, o = new Layer(KEY, d, u));
    return o;
  }
  function celOf(d, u, f) {
    var key = (d * LAYERS + u) * FRAMES + f, o = cels.get(key);
    if (!o) cels.set(key, o = new Cel(KEY, d, u, f));
    return o;
  }
  function imageByKey(key) {
    var o = images.get(key);
    if (!o) images.set(key, o = new Image(KEY, key));
    return o;
  }
  function imageOf(d, u, f) {
    return imageByKey((d * LAYERS + u) * FRAMES + f);
  }

  class Sprite {
    #d;
    constructor(key, d) { made('Sprite', key); this.#d = d; Object.freeze(this); }
    get width() { return H.width(this.#d); }
    set width(v) { H.setWidth(this.#d, int('sprite.width', 'the width', v)); }
    get height() { return H.height(this.#d); }
    set height(v) { H.setHeight(this.#d, int('sprite.height', 'the height', v)); }
    get filename() { return H.filename(this.#d); }
    set filename(v) { throw readOnly('Sprite', 'filename', 'saveAs(path) gives the sprite a file'); }
    get layerCount() { return H.layerCount(this.#d); }
    set layerCount(v) { throw readOnly('Sprite', 'layerCount', 'command.NewLayer() adds a layer'); }
    get totalFrames() { return H.frameCount(this.#d); }
    set totalFrames(v) { throw readOnly('Sprite', 'totalFrames', 'command.NewFrame() adds a frame'); }
    // How the file holds a pixel. The images of a script are RGBA in each mode.
    get colorMode() { return H.colorMode(this.#d); }
    set colorMode(v) { throw readOnly('Sprite', 'colorMode', "command.ChangePixelFormat({format: 'rgb'}) makes an RGB sprite"); }
    get layers() {
      var d = this.#d, count = H.layerCount(d), list = [];
      for (var i = 0; i < count; ++i) list.push(layerOf(d, H.layerUid(d, i)));
      return Object.freeze(list);
    }
    set layers(v) { throw readOnly('Sprite', 'layers', 'command.NewLayer() adds a layer'); }
    get frames() {
      var d = this.#d, count = H.frameCount(d), list = [];
      for (var i = 0; i < count; ++i) list.push(single('Frame', { number: i, duration: H.frameDuration(d, i) }));
      return Object.freeze(list);
    }
    set frames(v) { throw readOnly('Sprite', 'frames', 'command.NewFrame() adds a frame'); }
    get selection() {
      var d = this.#d, o = selections.get(d);
      H.width(d);
      if (!o) selections.set(d, o = new Selection(KEY, d));
      return o;
    }
    set selection(v) { throw readOnly('Sprite', 'selection', 'use sprite.selection.select(x, y, width, height)'); }
    // The sprite is also the document: `app.activeDocument.sprite` of LibreSprite still works.
    get sprite() { H.width(this.#d); return this; }
    set sprite(v) { throw readOnly('Sprite', 'sprite', ''); }
    layer(i) {
      var d = this.#d, u = H.layerUid(d, int('sprite.layer(i)', 'i', i));
      return u < 0 ? null : layerOf(d, u);
    }
    save() { H.save(this.#d); }
    saveAs(path, asCopy) {
      if (path === undefined || path === null) path = '';
      H.saveAs(this.#d, str('sprite.saveAs(path, asCopy)', 'the path', path), !!asCopy);
    }
    close() { H.close(this.#d); return true; }
    grid(area) {
      var o = options('sprite.grid', area, ['x', 'y', 'width', 'height', 'layer', 'frame']);
      var n = function (name, none) { return o[name] === undefined ? none : int('sprite.grid', name, o[name]); };
      return H.grid(this.#d, [n('x', 0), n('y', 0), n('width', -1), n('height', -1), n('layer', -1), n('frame', -1)]);
    }
    toString() {
      try {
        var d = this.#d, layerCount = H.layerCount(d), frameCount = H.frameCount(d);
        return 'Sprite "' + H.filename(d) + '" ' + H.width(d) + 'x' + H.height(d) + ', ' + layerCount +
          (layerCount === 1 ? ' layer, ' : ' layers, ') + frameCount + (frameCount === 1 ? ' frame' : ' frames');
      } catch (e) { return 'Sprite (closed)'; }
    }
  }
  strictClass('Sprite', Sprite);

  class Selection {
    #d;
    constructor(key, d) { made('Selection', key); this.#d = d; Object.freeze(this); }
    get bounds() {
      var b = H.selBounds(this.#d);
      return b.length ? { height: b[3], width: b[2], y: b[1], x: b[0] } : null;
    }
    set bounds(v) { throw readOnly('Selection', 'bounds', 'use select(x, y, width, height)'); }
    select(x, y, width, height) {
      var call = 'selection.select(x, y, width, height)';
      H.select(this.#d, int(call, 'x', x), int(call, 'y', y), int(call, 'width', width), int(call, 'height', height));
    }
    selectAll() { H.selectAll(this.#d); }
    deselect() { H.deselect(this.#d); }
    // The selection tools of LibreSprite. Each one changes the selection by its mode.
    lasso(points, given) {
      var call = 'selection.lasso(points, options)';
      var o = options(call, given, ['mode', 'frame']);
      H.selectTool(this.#d, call, [0, selectMode(call, o.mode), -1, wholeOr(call, 'frame', o.frame, -1), 0, 1],
        pointList(call, points, 1, false));
    }
    polygon(points, given) {
      var call = 'selection.polygon(points, options)';
      var o = options(call, given, ['mode', 'frame']);
      H.selectTool(this.#d, call, [1, selectMode(call, o.mode), -1, wholeOr(call, 'frame', o.frame, -1), 0, 1],
        pointList(call, points, 3, false));
    }
    magicWand(x, y, given) {
      var call = 'selection.magicWand(x, y, options)';
      var o = options(call, given, ['mode', 'tolerance', 'contiguous', 'layer', 'frame']);
      H.selectTool(this.#d, call, [2, selectMode(call, o.mode), wholeOr(call, 'layer', o.layer, -1),
        wholeOr(call, 'frame', o.frame, -1), ranged(call, 'tolerance', o.tolerance, 0, 255, 0),
        flag(call, 'contiguous', o.contiguous, true) ? 1 : 0], [int(call, 'x', x), int(call, 'y', y), 1]);
    }
    toString() {
      var b = this.bounds;
      return b ? 'Selection ' + b.width + 'x' + b.height + ' at (' + b.x + ', ' + b.y + ')' : 'Selection (empty)';
    }
  }
  strictClass('Selection', Selection);

  class Layer {
    #d; #u;
    constructor(key, d, u) { made('Layer', key); this.#d = d; this.#u = u; Object.freeze(this); }
    get name() { return H.layerName(this.#d, this.#u); }
    set name(v) { H.setLayerName(this.#d, this.#u, str('layer.name', 'the name', v)); }
    get isVisible() { return H.layerVisible(this.#d, this.#u); }
    set isVisible(v) { H.setLayerVisible(this.#d, this.#u, !!v); }
    cel(frame) {
      var f = int('layer.cel(frame)', 'the frame', frame);
      return H.hasCel(this.#d, this.#u, f) ? celOf(this.#d, this.#u, f) : null;
    }
    createCel(frame) {
      var f = H.createCel(this.#d, this.#u, int('layer.createCel(frame)', 'the frame', frame));
      return celOf(this.#d, this.#u, f);
    }
    toString() {
      try { return 'Layer "' + H.layerName(this.#d, this.#u) + '"'; } catch (e) { return 'Layer (removed)'; }
    }
  }
  strictClass('Layer', Layer);

  class Cel {
    #d; #u; #f;
    constructor(key, d, u, f) { made('Cel', key); this.#d = d; this.#u = u; this.#f = f; Object.freeze(this); }
    get x() { return H.celX(this.#d, this.#u, this.#f); }
    set x(v) { H.setCelX(this.#d, this.#u, this.#f, int('cel.x', 'x', v)); }
    get y() { return H.celY(this.#d, this.#u, this.#f); }
    set y(v) { H.setCelY(this.#d, this.#u, this.#f, int('cel.y', 'y', v)); }
    setPosition(x, y) {
      var call = 'cel.setPosition(x, y)';
      x = int(call, 'x', x); y = int(call, 'y', y);
      H.setCelX(this.#d, this.#u, this.#f, x);
      H.setCelY(this.#d, this.#u, this.#f, y);
    }
    get image() { H.celX(this.#d, this.#u, this.#f); return imageOf(this.#d, this.#u, this.#f); }
    set image(v) { throw readOnly('Cel', 'image', 'use cel.image.putImageData(bytes)'); }
    toString() {
      try { return 'Cel at (' + this.x + ', ' + this.y + '), frame ' + this.#f; } catch (e) { return 'Cel (removed)'; }
    }
  }
  strictClass('Cel', Cel);

  // An image holds one number for its sprite, layer and frame: the host finds the picture again at each call.
  class Image {
    #k;
    constructor(key, k) { made('Image', key); this.#k = k; Object.freeze(this); }
    get width() { return H.imageWidth(this.#k); }
    set width(v) { throw readOnly('Image', 'width', 'command.SpriteSize({width, height}) changes the size'); }
    get height() { return H.imageHeight(this.#k); }
    set height(v) { throw readOnly('Image', 'height', 'command.SpriteSize({width, height}) changes the size'); }
    // 0 is RGB: 4 bytes for each pixel.
    get format() { H.imageWidth(this.#k); return 0; }
    set format(v) { throw readOnly('Image', 'format', 'each image is RGBA'); }
    get stride() { return H.imageWidth(this.#k) * 4; }
    set stride(v) { throw readOnly('Image', 'stride', ''); }
    getPixel(x, y) { return H.getPixel(this.#k, x, y); }
    putPixel(x, y, color) { H.putPixel(this.#k, x, y, color); }
    clear(color) { H.clear(this.#k, color === undefined ? 0 : color); }
    getImageData() { return H.getImageData(this.#k); }
    putImageData(data) {
      var bytes = bytesOf('putImageData', data);
      if (!bytes)
        throw new TypeError('putImageData(data): the data must be a Uint8Array, and it is ' + describe(data) +
          (Array.isArray(data) ? '. Use new Uint8Array(array).' : '.'));
      H.putImageData(this.#k, bytes);
    }
    // The pixels of this image as text, as sprite.grid() gives them. Positions are in the image.
    grid(area) {
      var o = options('image.grid', area, ['x', 'y', 'width', 'height']);
      var n = function (name, none) { return o[name] === undefined ? none : int('image.grid', name, o[name]); };
      return H.imageGrid(this.#k, [n('x', 0), n('y', 0), n('width', -1), n('height', -1)]);
    }
    toString() {
      try { return 'Image ' + this.width + 'x' + this.height; } catch (e) { return 'Image (removed)'; }
    }
  }
  strictClass('Image', Image);

  // --- app ---------------------------------------------------------------------------------------------

  // LibreSprite turns a number into a colour like this: below 0 is 0, above the largest colour is the largest.
  function colour(c) {
    c = +c;
    if (!(c > 0)) return 0;
    return c >= 4294967295 ? 4294967295 : Math.floor(c);
  }

  var pixelColor = single('pixelColor', {
    rgba: function (r, g, b, a) {
      return ((((a === undefined ? 255 : a) & 255) << 24) | ((b & 255) << 16) | ((g & 255) << 8) | (r & 255)) >>> 0;
    },
    rgbaR: function (c) { return colour(c) & 255; },
    rgbaG: function (c) { return (colour(c) >>> 8) & 255; },
    rgbaB: function (c) { return (colour(c) >>> 16) & 255; },
    rgbaA: function (c) { return (colour(c) >>> 24) & 255; },
  });

  function activeSprite() {
    var d = H.activeDoc();
    return d < 0 ? null : spriteOf(d);
  }

  var app = single('app', {
    open: function (path) { return spriteOf(H.open(str('app.open(path)', 'the path', path))); },
    get activeSprite() { return activeSprite(); },
    set activeSprite(v) { throw readOnly('app', 'activeSprite', 'the active sprite is the one that was opened or made last'); },
    get activeDocument() { return activeSprite(); },
    set activeDocument(v) { throw readOnly('app', 'activeDocument', 'the active sprite is the one that was opened or made last'); },
    get activeImage() {
      var key = H.activeImage();
      return key < 0 ? null : imageByKey(key);
    },
    set activeImage(v) { throw readOnly('app', 'activeImage', 'use sprite.layer(i).cel(frame).image for another image'); },
    get activeLayerNumber() { return H.activeLayer(); },
    set activeLayerNumber(v) { throw readOnly('app', 'activeLayerNumber', 'use sprite.layer(i).cel(frame).image to work on another layer'); },
    get activeFrameNumber() { return H.activeFrame(); },
    set activeFrameNumber(v) { throw readOnly('app', 'activeFrameNumber', 'use sprite.layer(i).cel(frame).image to work on another frame'); },
    // Rules as data: the same object that `pixel-engine check` reads from a JSON file.
    check: function (rules) {
      if (rules === null || typeof rules !== 'object')
        throw new TypeError('app.check(rules): rules must be an object with "rules", or a list of such objects, and it is ' + describe(rules) + '.');
      return JSON.parse(H.check(JSON.stringify(rules)));
    },
    pixelColor: pixelColor,
    version: H.version(),
    platform: H.platform(),
    // The changes that `work` makes are one undo step. An error in `work` puts them back.
    transaction: function (work) {
      if (typeof work !== 'function')
        throw new TypeError('app.transaction(work): work must be a function, and it is ' + describe(work) + '.');
      H.transaction(true, false);
      var result;
      try { result = work(); } catch (e) { H.transaction(false, false); throw e; }
      H.transaction(false, true);
      return result;
    },
  });

  // --- command -----------------------------------------------------------------------------------------

  var command = single('command', {
    NewFile: function (given) {
      var call = 'command.NewFile';
      var o = options(call, given, ['width', 'height', 'color-mode', 'background']);
      if (o.width === undefined || o.height === undefined)
        throw new Error(call + ' needs width and height: command.NewFile({width: 16, height: 16}). ' +
          'Without them LibreSprite shows the window "New Sprite", and ' + NO_WINDOW + '.');
      var mode = o['color-mode'];
      if (mode === 'indexed' || mode === 'grayscale')
        throw new Error(call + ': the color-mode "' + mode + '" is not in the engine. A new sprite is RGB.');
      if (mode !== undefined && mode !== '' && mode !== 'rgb')
        throw new TypeError(call + ': the color-mode must be "rgb", and it is ' + describe(mode) + '.');
      var grounds = ['transparent', 'white', 'black'];
      var ground = o.background === undefined || o.background === '' ? 0 : grounds.indexOf(o.background);
      if (ground < 0)
        throw new TypeError(call + ': the background must be "transparent", "white" or "black", and it is ' + describe(o.background) + '.');
      H.newFile(whole(call, 'width', o.width), whole(call, 'height', o.height), ground);
      // LibreSprite returns 1. Agents write `const sprite = command.NewFile(...)`, so the engine returns the sprite.
      return activeSprite();
    },
    NewLayer: function (given) {
      var o = options('command.NewLayer', given, ['name', 'top', 'ask']);
      if (o.ask === true || o.ask === 'true')
        throw new Error('command.NewLayer({ask: true}) needs the window "New Layer", and ' + NO_WINDOW + '. Give the name: command.NewLayer({name: "ink"}).');
      H.newLayer(o.name === undefined || o.name === null ? '' : String(o.name), o.top === true || o.top === 'true');
      return 1;
    },
    NewFrame: function (given) {
      options('command.NewFrame', given, []);
      H.newFrame();
      return 1;
    },
    CropSprite: function (given) {
      options('command.CropSprite', given, []);
      return H.cropSprite() ? 1 : 0;
    },
    SpriteSize: function (given) {
      var call = 'command.SpriteSize';
      var o = options(call, given, ['width', 'height', 'use-ui', 'resize-method']);
      var method = o['resize-method'];
      if (method === 'bilinear' || method === 'rotsprite')
        throw new Error(call + ': the resize-method "' + method + '" is not in the engine. The engine has "nearest-neighbor".');
      var side = function (name) {
        return o[name] === undefined || o[name] === '' ? 0 : whole(call, name, o[name]);
      };
      H.spriteSize(side('width'), side('height'));
      return 1;
    },
    ChangePixelFormat: function (given) {
      var call = 'command.ChangePixelFormat';
      var o = options(call, given, ['format', 'dithering']);
      if (o.format === 'indexed' || o.format === 'grayscale')
        throw new Error(call + ': the engine changes a sprite to "rgb" only, and the format is "' + o.format + '".');
      if (o.format !== 'rgb')
        throw new TypeError(call + ": the format must be 'rgb', and it is " + describe(o.format) + '.');
      return H.toRgb() ? 1 : 0;
    },
    Undo: function (given) {
      options('command.Undo', given, []);
      return H.undo() ? 1 : 0;
    },
  });

  // --- fs ----------------------------------------------------------------------------------------------
  // Each call does its work at once and gives a Promise, as in LibreSprite.

  function promise(work) {
    return new Promise(function (resolve, reject) {
      try { resolve(work()); } catch (e) { reject(e); }
    });
  }

  // 0 is text, 1 is bytes, 2 is base64.
  function encoding(o) {
    if (o === undefined || o === null || typeof o === 'string') return o === 'binary' ? 1 : o === 'base64' ? 2 : 0;
    if (o.binary === true || o.encoding === 'binary') return 1;
    if (o.base64 === true || o.encoding === 'base64') return 2;
    return 0;
  }

  var fs = single('fs', {
    readFile: function (path, o) {
      return promise(function () { return H.fsRead(str('fs.readFile(path)', 'the path', path), encoding(o)); });
    },
    writeFile: function (path, content, o) {
      return promise(function () {
        var call = 'fs.writeFile(path, content)';
        str(call, 'the path', path);
        if (typeof content === 'string') return H.fsWriteText(path, content, encoding(o) === 2);
        var bytes = bytesOf(call, content);
        if (!bytes) throw new TypeError(call + ': the content must be a string or a Uint8Array, and it is ' + describe(content) + '.');
        return H.fsWriteBytes(path, bytes);
      });
    },
    stat: function (path) {
      return promise(function () { return H.fsStat(str('fs.stat(path)', 'the path', path)); });
    },
    listDir: function (path) {
      return promise(function () { return H.fsList(str('fs.listDir(path)', 'the path', path)); });
    },
    copyFile: function (from, to, append) {
      return promise(function () {
        var call = 'fs.copyFile(from, to)';
        return H.fsCopy(str(call, 'the first path', from), str(call, 'the second path', to), !!append);
      });
    },
    deleteFile: function (path) {
      return promise(function () { return H.fsDelete(str('fs.deleteFile(path)', 'the path', path)); });
    },
  });

  // --- The other globals -------------------------------------------------------------------------------

  var console = single('console', {
    log: function () { H.log(Array.prototype.map.call(arguments, show).join(' ')); },
    assert: function (ok) {
      if (ok) return;
      var rest = Array.prototype.slice.call(arguments, 1).map(show).join(' ');
      H.log('Assertion failed' + (rest ? ': ' + rest : ''));
    },
  });

  // --- tools ------------------------------------------------------------------------------------------
  // Each call runs one tool of LibreSprite on the active sprite, with the same pixels. One call is one
  // undo step. The numbers go to the host in this order: tool, ink, layer, frame, colour, opacity,
  // brush type, brush size, brush angle, filled, tolerance, contiguous. -1 means "not given".

  var STROKE_TOOLS = ['pencil', 'eraser', 'contour'];
  var OTHER_TOOLS = { spray: 1, blur: 1, jumble: 1, curve: 1, polygon: 1 };
  var INKS = ['paint', 'paint_fg', 'paint_bg', 'paint_copy', 'paint_lock_alpha', 'eraser', 'replace_fg_with_bg', 'replace_bg_with_fg'];
  var OTHER_INKS = { selection: 1, shading: 1, pick_fg: 1, pick_bg: 1, zoom: 1, scroll: 1, move: 1, slice: 1, blur: 1, jumble: 1 };
  var BRUSHES = ['circle', 'square', 'line'];
  var PATTERNS = ['aligned_to_source', 'aligned_to_destination', 'paint_brush'];
  var SHARED = ['tool', 'ink', 'brush', 'color', 'opacity', 'layer', 'frame'];

  function given(v) { return v !== undefined && v !== null; }

  function wholeOr(call, name, v, none) {
    if (!given(v)) return none;
    var n = int(call, name, v);
    if (n < 0) throw new RangeError(call + ': ' + name + ' ' + n + ' does not exist. The first ' + name + ' is 0.');
    return n;
  }

  function ranged(call, name, v, low, high, none) {
    if (!given(v)) return none;
    var n = int(call, name, v);
    if (n < low || n > high)
      throw new RangeError(call + ': ' + name + ' must be from ' + low + ' to ' + high + ', and it is ' + n + '.');
    return n;
  }

  function flag(call, name, v, none) {
    if (!given(v)) return none;
    if (typeof v !== 'boolean') throw new TypeError(call + ': ' + name + ' must be true or false, and it is ' + describe(v) + '.');
    return v;
  }

  function oneOf(call, name, v, names, others, why) {
    if (typeof v !== 'string') throw new TypeError(call + ': ' + name + ' must be a string, and it is ' + describe(v) + '.');
    var at = names.indexOf(v);
    if (at >= 0) return at;
    if (others && hasOwn.call(others, v)) throw new Error(call + ': ' + name + ' "' + v + '" is not in the engine. ' + why);
    throw new TypeError(call + ': ' + name + ' must be one of "' + names.join('", "') + '", and it is ' + describe(v) + '.');
  }

  function selectMode(call, v) {
    return given(v) ? oneOf(call, 'the mode', v, ['replace', 'add', 'subtract']) : 0;
  }

  function colourOf(call, v) {
    var hint = ' Make a colour with app.pixelColor.rgba(red, green, blue, alpha).';
    if (typeof v !== 'number' || v !== v || v === Infinity || v === -Infinity)
      throw new TypeError(call + ': the color must be a number, and it is ' + describe(v) + '.' + hint);
    var n = Math.trunc(v);
    if (n < 0 || n > 4294967295)
      throw new RangeError(call + ': the color ' + n + ' is not from 0 to 4294967295.' + hint + ' A colour from bit operators can be negative: add `>>> 0`.');
    return n;
  }

  // The points of a stroke as numbers: x, y and pressure for each point.
  function pointList(call, points, least, pressures) {
    var form = pressures ? '[x, y] or [x, y, pressure]' : '[x, y]';
    if (!Array.isArray(points))
      throw new TypeError(call + ': points must be an array of ' + form + ', and it is ' + describe(points) + '.');
    if (points.length < least)
      throw new RangeError(call + ': points needs ' + least + (least === 1 ? ' point' : ' points') + ' or more, and it has ' + points.length + '.');
    var flat = new Array(points.length * 3);
    for (var i = 0; i < points.length; ++i) {
      var p = points[i], where = 'point ' + i;
      if (!Array.isArray(p) && !ArrayBuffer.isView(p))
        throw new TypeError(call + ': ' + where + ' must be ' + form + ', and it is ' + describe(p) + '.');
      if (p.length < 2) throw new RangeError(call + ': ' + where + ' needs x and y, and it has ' + p.length + ' value(s).');
      flat[i * 3] = int(call, 'x of ' + where, p[0]);
      flat[i * 3 + 1] = int(call, 'y of ' + where, p[1]);
      var pressure = 1;
      // LibreSprite reads a third value that is not a number as the pressure 0. The engine gives an error.
      if (pressures && p.length > 2) {
        pressure = p[2];
        if (typeof pressure !== 'number' || !(pressure >= 0 && pressure <= 1))
          throw new RangeError(call + ': the pressure of ' + where + ' must be a number from 0 to 1, and it is ' + describe(pressure) + '.');
      }
      flat[i * 3 + 2] = pressure;
    }
    return flat;
  }

  // The values that each tool call has. `tool` is the number of the tool, and `size` its brush size
  // when the script gives none.
  function toolNumbers(call, o, tool, size) {
    var n = [tool, -1, -1, -1, -1, 255, 0, size, 0, 0, 0, 1];
    if (given(o.ink)) n[1] = oneOf(call, 'the ink', o.ink, INKS, OTHER_INKS, 'It has the inks "' + INKS.join('", "') + '".');
    n[2] = wholeOr(call, 'layer', o.layer, -1);
    n[3] = wholeOr(call, 'frame', o.frame, -1);
    if (given(o.color)) n[4] = colourOf(call, o.color);
    n[5] = ranged(call, 'opacity', o.opacity, 0, 255, 255);
    if (given(o.brush)) {
      var b = options(call + ', brush', o.brush, ['type', 'size', 'angle', 'pattern', 'image']);
      if (b.type === 'image' || given(b.image))
        throw new Error(call + ': an image brush is not in the engine. It has the brush types "' + BRUSHES.join('", "') + '".');
      if (given(b.type)) n[6] = oneOf(call, 'the brush type', b.type, BRUSHES);
      n[7] = ranged(call, 'the brush size', b.size, 1, 256, size);
      n[8] = ranged(call, 'the brush angle', b.angle, 0, 359, 0);
      if (given(b.pattern)) oneOf(call, 'the brush pattern', b.pattern, PATTERNS);
    }
    return n;
  }

  // A tool with two corners: line, rectangle and ellipse.
  function shape(name, tool, canFill) {
    return function (given_) {
      var call = 'tools.' + name;
      var names = SHARED.concat(['x1', 'y1', 'x2', 'y2'], canFill ? ['filled'] : []);
      var o = options(call, required(call, given_, '{x1, y1, x2, y2}'), names);
      sameTool(call, o.tool, name);
      var n = toolNumbers(call, o, tool, 1);
      if (canFill) n[9] = flag(call, 'filled', o.filled, false) ? 1 : 0;
      ['x1', 'y1', 'x2', 'y2'].forEach(function (k) {
        if (!given(o[k])) throw new TypeError(call + ' needs x1, y1, x2 and y2, and ' + k + ' is not given.');
      });
      H.paint(call, n, [int(call, 'x1', o.x1), int(call, 'y1', o.y1), 1, int(call, 'x2', o.x2), int(call, 'y2', o.y2), 1]);
    };
  }

  function required(call, o, form) {
    if (o === undefined || o === null) throw new TypeError(call + ' needs one object with named values: ' + call + '(' + form + ').');
    return o;
  }

  // LibreSprite lets `tool` change the tool of tools.line and the others. The engine does not.
  function sameTool(call, tool, name) {
    if (given(tool) && tool !== name)
      throw new Error(call + ' is the tool "' + name + '", and the tool is ' + describe(tool) + '. Leave `tool` out.');
  }

  var tools = single('tools', {
    stroke: function (given_) {
      var call = 'tools.stroke';
      var o = options(call, required(call, given_, '{tool, points}'), SHARED.concat(['points', 'filled']));
      var tool = given(o.tool) ? oneOf(call, 'the tool', o.tool, STROKE_TOOLS, OTHER_TOOLS,
        'tools.stroke has the tools "' + STROKE_TOOLS.join('", "') + '".') : 0;
      // The eraser of LibreSprite has a brush of 8 pixels when the script gives no size.
      var n = toolNumbers(call, o, tool, tool === 1 ? 8 : 1);
      flag(call, 'filled', o.filled, false);
      if (!given(o.points)) throw new TypeError(call + ' needs points: an array of [x, y] or [x, y, pressure].');
      H.paint(call, n, pointList(call, o.points, 1, true));
    },
    line: shape('line', 3, false),
    rectangle: shape('rectangle', 4, true),
    ellipse: shape('ellipse', 5, true),
    fill: function (given_) {
      var call = 'tools.fill';
      var o = options(call, required(call, given_, '{x, y}'), SHARED.concat(['x', 'y', 'tolerance', 'contiguous']));
      sameTool(call, o.tool, 'paint_bucket');
      var n = toolNumbers(call, o, 6, 1);
      n[10] = ranged(call, 'tolerance', o.tolerance, 0, 255, 0);
      n[11] = flag(call, 'contiguous', o.contiguous, true) ? 1 : 0;
      if (!given(o.x) || !given(o.y)) throw new TypeError(call + ' needs x and y.');
      H.paint(call, n, [int(call, 'x', o.x), int(call, 'y', o.y), 1]);
    },
  });

  var ColorMode = single('ColorMode', { RGB: 0, GRAYSCALE: 1, INDEXED: 2, BITMAP: 3 });

  var globals = { app: app, command: command, fs: fs, console: console, tools: tools, ColorMode: ColorMode };
  Object.keys(globals).forEach(function (name) {
    Object.defineProperty(globalThis, name, { value: globals[name], writable: false, configurable: false, enumerable: true });
  });

  return { show: show };
})
