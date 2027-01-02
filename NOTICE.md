# Notices

## pixel-engine

pixel-engine is free software. You can redistribute it and change it under the terms of the GNU General Public License, version 2 only, as the Free Software Foundation published it. The full text is in [LICENSE](LICENSE).

pixel-engine comes with NO WARRANTY, to the extent that the law permits. See sections 11 and 12 of the licence.

SPDX licence identifier: `GPL-2.0-only`.

The pictures, sprites and files that you make with pixel-engine are yours. The licence applies to the program, not to its output.

A program or an agent that communicates with pixel-engine through its command line or its MCP server (arguments, standard input and output) is normally a separate work. It does not come under the licence of pixel-engine only because it uses pixel-engine. Whether two components are one combined work depends on how they interact: the mechanism of communication alone does not decide it. The engine as a Rust library linked into another program is not a separate program.

## Code that follows LibreSprite and Aseprite

pixel-engine gives the same pixels and the same file contents as LibreSprite. Some of its files follow LibreSprite's source code. LibreSprite is a fork of Aseprite at its last commit under the GPL version 2 (2016). Each file below has a notice at its top that says what it follows and that it was changed.

| File of pixel-engine | Follows, in LibreSprite | Licence of the source |
| - | - | - |
| `src/tools.rs` | `src/app/tools` (the tool loop, strokes, pressure, inks) | GPL-2.0-only |
| | `src/doc`, `src/base`, `src/gfx` (lines, ellipses, polygon fill, flood fill, brushes, masks) | MIT |
| `src/ase.rs` | `src/app/file/ase_format.cpp` (the `.ase` reader and writer) | GPL-2.0-only |
| | `src/doc` (the document model) | MIT |
| `src/flatten.rs` | `src/render`, `src/doc` | MIT |
| `src/blend.rs` | `src/doc` (the blend functions) | MIT |
| `src/script/session.rs`, `src/script/host.rs`, `src/script/prelude.js` | `src/app/script` (the script API) | GPL-2.0-only |

The copyright of the GPL-2.0-only sources:

```
Aseprite    | Copyright (C) 2001-2016 David Capello
LibreSprite | Copyright (C) 2021-2026 LibreSprite contributors
```

They are under the GNU General Public License version 2, the same licence as pixel-engine.

The MIT sources have this notice. The `LICENSE.txt` file of each MIT folder in LibreSprite has one copyright line: `src/doc` 2001-2015, `src/render` 2001-2014, `src/gfx` 2001-2014, `src/base` 2001-2016, all David Capello. The file headers in those folders give years up to 2016. LibreSprite's own changes to `src/doc` (for example the brush sizes up to 256 and the brush scale for pressure, which `src/tools.rs` follows) are under the same MIT licence, by the LibreSprite contributors.

```
Copyright (c) 2001-2016 David Capello
Copyright (C) 2026 LibreSprite contributors

Permission is hereby granted, free of charge, to any person obtaining
a copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so, subject to
the following conditions:

The above copyright notice and this permission notice shall be
included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE
LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION
WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## Code that LibreSprite took from other projects

Some MIT functions of LibreSprite that `src/tools.rs` follows came from other projects. Their file headers in LibreSprite say so.

| Function in `src/tools.rs` | In LibreSprite | From |
| - | - | - |
| `line`, `line_float` | `algo_line`, `algo_line_float` (`src/doc/algo.cpp`) | Allegro 4, `src/gfx.c` (Shawn Hargreaves and others) |
| `ellipse`, `ellipse_fill` | `algo_ellipse`, `algo_ellipsefill` (`src/doc/algo.cpp`) | Allegro 4: "Copyright (C) 2002 by Elias Pschernig" |
| `flood_fill` | `src/doc/algorithm/floodfill.cpp` | Allegro 4: "By Shawn Hargreaves", changed by David Capello |
| `polygon` | `src/doc/algorithm/polygon.cpp` | The GD graphics library: "an adaptation from Matthieu Haller code" |

Allegro 4 is gift-ware: "You may use, modify, redistribute, and generally hack it about in any way you like, and you do not have to give us anything in return." It asks for credit and does not require it. This section gives it.

The GD library requires its notice in documentation that users can read. This is the whole notice, from `COPYING` of libgd, read on 2026-12-12:

```
Credits and license terms:

In order to resolve any possible confusion regarding the authorship of
gd, the following copyright statement covers all of the authors who
have required such a statement. If you are aware of any oversights in
this copyright notice, please contact Pierre-A. Joye who will be
pleased to correct them.

* Portions copyright 1994, 1995, 1996, 1997, 1998, 1999, 2000, 2001,
  2002, 2003, 2004 by Cold Spring Harbor Laboratory. Funded under
  Grant P41-RR02188 by the National Institutes of Health.

* Portions copyright 1996, 1997, 1998, 1999, 2000, 2001, 2002, 2003,
  2004 by Boutell.Com, Inc.

* Portions relating to GD2 format copyright 1999, 2000, 2001, 2002,
  2003, 2004 Philip Warner.

* Portions relating to PNG copyright 1999, 2000, 2001, 2002, 2003,
  2004 Greg Roelofs.

* Portions relating to gdttf.c copyright 1999, 2000, 2001, 2002,
  2003, 2004 John Ellson (ellson@graphviz.org).

* Portions relating to gdft.c copyright 2001, 2002, 2003, 2004 John
  Ellson (ellson@graphviz.org).

* Portions copyright 2000, 2001, 2002, 2003, 2004, 2005, 2006, 2007,
  2008 Pierre-Alain Joye (pierre@libgd.org).

* Portions relating to JPEG and to color quantization copyright
  2000, 2001, 2002, 2003, 2004, Doug Becker and copyright (C) 1994,
  1995, 1996, 1997, 1998, 1999, 2000, 2001, 2002, 2003, 2004 Thomas
  G. Lane. This software is based in part on the work of the
  Independent JPEG Group. See the file README-JPEG.TXT for more
  information.

* Portions relating to GIF compression copyright 1989 by Jef
  Poskanzer and David Rowley, with modifications for thread safety
  by Thomas Boutell.

* Portions relating to GIF decompression copyright 1990, 1991, 1993
  by David Koblas, with modifications for thread safety by Thomas
  Boutell.

* Portions relating to WBMP copyright 2000, 2001, 2002, 2003, 2004
  Maurice Szmurlo and Johan Van den Brande.

* Portions relating to GIF animations copyright 2004 Jaakko Hyvätti
  (jaakko.hyvatti@iki.fi)

Permission has been granted to copy, distribute and modify gd in
any context without fee, including a commercial application,
provided that this notice is present in user-accessible supporting
documentation.

This does not affect your ownership of the derived work itself,
and the intent is to assure proper credit for the authors of gd,
not to interfere with your productive use of gd. If you have
questions, ask. "Derived works" includes all programs that utilize
the library. Credit must be given in user-accessible
documentation.

This software is provided "AS IS." The copyright holders disclaim
all warranties, either express or implied, including but not
limited to implied warranties of merchantability and fitness for a
particular purpose, with respect to this code and accompanying
documentation.

Although their code does not appear in the current release, the
authors wish to thank David Koblas, David Rowley, and Hutchison
Avenue Software Corporation for their prior contributions.
```

"Aseprite" and "LibreSprite" are the names of those projects. pixel-engine is not part of them and is not made or endorsed by their authors.

## Dependencies

The binary contains the Rust packages that `Cargo.lock` lists, among them QuickJS-NG (MIT, through `rquickjs-sys`). Each one has a licence that is compatible with the GPL version 2. `tests/licences.rs` checks this for each package.

## Third-party packages

The licence texts of the Rust packages in the binary, and of the QuickJS-NG C source, are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
