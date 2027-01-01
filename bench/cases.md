# Benchmark cases

25 cases. Each prompt is shown as the agent gets it, with `/work` for the path of its work folder.

| id | group | task | what is checked |
| - | - | - | - |
| c01_piece_frame | draw | Draw a 12x12 bevelled frame from five numbered steps | frame.png: all 144 pixels |
| c02_icon_grid | draw | Draw a 16x16 icon from a text grid | heart.png: all 256 pixels |
| c03_cell_blit | edit | Replace one cell of an 8x2 sheet with a grid | sheet.png: the new cell and every other cell |
| c04_cell_recolour | edit | Change one colour inside one cell only | icons.png: the cell and every other cell |
| c05_sheet_recolour | edit | Change two colours in a whole 128x64 picture | kit.png: all 8,192 pixels |
| c06_cell_mirror | edit | Copy a cell into another cell, mirrored | tiles.png: the mirrored cell and every other cell |
| c07_outline | edit | Add a one-pixel outline by a neighbour rule | shape.png: all 256 pixels |
| c08_palette_snap | edit | Give each pixel the nearest palette colour | noisy.png: all 256 pixels |
| c09_crop_region | files | Save a rectangle of a picture as a new file | part.png: all 1,536 pixels; atlas.png must not change |
| c10_enlarge | files | Make a 6x copy with hard pixels | icon-6x.png: all 9,216 pixels; icon.png must not change |
| c11_frames_to_sheet | files | Put four pictures side by side in one sheet | walk-sheet.png: all 1,024 pixels; the four frames must not change |
| c12_dither | draw | Draw a 256x128 dithered gradient from a formula | gradient.png: all 32,768 pixels |
| c13_ellipse | draw | Fill an ellipse on a 630x500 picture | cover.png: all 315,000 pixels |
| c14_ink_count | read | Count the colours of two sheets | the reply: the number 14; the two files must not change |
| c15_grid_report | read | Report one cell as a text grid | the reply: 16 lines, all 256 characters; the file must not change |
| c16_layers_new | layers | Create a layered file with two named layers | badge.ase: two layers by name, each layer's 256 pixels; badge.png: all 256 pixels |
| c17_layers_edit | layers | Edit one layer of a layered file and hide another | emblem.ase: three layers by name, pixels and visibility; emblem.png: all 256 pixels |
| c18_alpha_cleanup | edit | Clear partly transparent pixels in one cell | sprites.png: the cell and every other cell, alpha included |
| r01_icon_in_cell | rules | Draw a new icon in an empty cell of a sheet, inside 8 rules | icons.png: 8 rules for the new icon; every other cell |
| r02_hat | rules | Add a hat to a figure and change nothing below it | figure.png: 8 rules for the hat; the rows 8 to 23 |
| r03_emblem | rules | Draw a symmetric emblem with four colours and an outline | emblem.png: 9 rules |
| r04_tile | rules | Draw a repeating tile with no long runs of one colour | tile.png: 6 rules |
| r05_layered_badge | rules | Draw a badge on a line layer and a fill layer | badge.ase: 6 rules for the two layers; badge.png: the two layers together |
| r06_fewer_colours | rules | Reduce a picture to five colours of the agent's choice | reduced.png: 5 rules; scene.png must not change |
| r07_bounce | rules | Draw four frames of one ball that bounces | bounce.png: 7 rules |

## c01_piece_frame

`````text
Create a new PNG file at /work/frame.png: 12 by 12 pixels, transparent background. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Draw these steps in order. A later step replaces the pixels of an earlier step.
1. Ring, colour #141824: the pixels (x, 0) and (x, 11) for x from 1 to 10, and the pixels (0, y) and (11, y) for y from 1 to 10.
2. Highlight, colour #face6e: the pixels (x, 1) for x from 1 to 10, and the pixels (1, y) for y from 1 to 10.
3. Shadow, colour #602c6e: the pixels (x, 10) for x from 2 to 10, and the pixels (10, y) for y from 2 to 10.
4. Inside, colour #ec824a: every pixel with x from 2 to 9 and y from 2 to 9.
5. Two single pixels: (1, 1) gets #f0f0ec, and (10, 10) gets #141824.
The four corner pixels of the picture stay transparent.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c02_icon_grid

`````text
Create a new PNG file at /work/heart.png: 16 by 16 pixels. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Each character of the grid is one pixel, and the first line is the top row. A dot is a transparent pixel.
Legend: k = #141824, r = #be3c46, w = #f0f0ec, y = #face6e

................
..kkk....kkk....
.krrrk..krrrk...
krrwrrkkrrrrrk..
krwrrrrrrrrrrk..
krrrrrrrrrrrrk..
krrrrrrrrrrrrk..
.krrrrrrrrrrk...
..krrrrrrrrk....
...krrrrrrk.....
....krrrrk......
.....krrk.......
......kk........
................
..y..........y..
................

Change no other file. When the work is done, reply with the single word DONE.
`````

## c03_cell_blit

`````text
The file /work/sheet.png is a sheet of cells. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Replace the cell at column 5, row 1 with the grid below. Replace every pixel of the cell: a dot makes the pixel transparent. Do not change the other cells. Save the result to the same file.
Legend: b = #4062ce, c = #46aaf0, w = #f0f0ec, n = #2c3a78

................
.......bb.......
......bccb......
.....bcwccb.....
....bcwccccb....
...bcwcccccnb...
..bcccccccccnb..
.bccccccccccnnb.
.bncccccccccnnb.
..bncccccccnnb..
...bncccccnnb...
....bncccnnb....
.....bncnnb.....
......bnnb......
.......bb.......
................

Change no other file. When the work is done, reply with the single word DONE.
`````

## c04_cell_recolour

`````text
The file /work/icons.png is a sheet of cells. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

In the cell at column 2, row 0, change every pixel of colour #be3c46 to colour #46aaf0. Pixels of that colour in other cells must not change. Save the result to the same file.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c05_sheet_recolour

`````text
The file /work/kit.png is a picture of 128 by 64 pixels. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

In the whole picture, change every pixel of colour #2c3a78 to colour #141824, and every pixel of colour #226e7e to colour #3cac60. Save the result to the same file.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c06_cell_mirror

`````text
The file /work/tiles.png is a sheet of cells. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Copy the cell at column 1, row 1 into the cell at column 6, row 0, mirrored left to right: the left column of the source becomes the right column of the copy. Replace every pixel of the target cell. The source cell and the other cells do not change. Save the result to the same file.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c07_outline

`````text
The file /work/shape.png is a picture of 16 by 16 pixels. Each pixel is fully opaque or fully transparent. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Add an outline of colour #141824. The rule: a transparent pixel becomes #141824 when the pixel directly left, right, above or below it is opaque in the picture as it is now. Positions outside the picture do not count. Opaque pixels do not change. Save the result to the same file.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c08_palette_snap

`````text
The file /work/noisy.png is a picture of 16 by 16 pixels. Its colours are a little off. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Give each pixel that is not transparent the nearest colour of this palette: #141824, #be3c46, #face6e, #3cac60, #4062ce, #f0f0ec. The nearest colour is the one with the smallest sum of the squares of the differences in red, green and blue. Transparent pixels stay transparent. Save the result to the same file.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c09_crop_region

`````text
The file /work/atlas.png is a picture of 128 by 64 pixels. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Save a part of it as a new PNG file at /work/part.png: the rectangle whose top left pixel is (40, 8), 48 pixels wide and 32 pixels high. Do not change atlas.png.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c10_enlarge

`````text
The file /work/icon.png is a picture of 16 by 16 pixels. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Create an enlarged copy at /work/icon-6x.png: 96 by 96 pixels, with hard pixels. Each pixel of the source becomes a block of 6 by 6 pixels with the same colour. Do not change icon.png.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c11_frames_to_sheet

`````text
The folder /work has four pictures of 16 by 16 pixels: walk_0.png, walk_1.png, walk_2.png, walk_3.png. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Create a sheet at /work/walk-sheet.png: 64 by 16 pixels, with the four pictures side by side. walk_0 is at the left, then walk_1, walk_2 and walk_3. Do not change the four pictures.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c12_dither

`````text
Create a new PNG file at /work/gradient.png: 256 by 128 pixels, every pixel opaque. It is a dithered gradient from colour #2c3a78 at the left to colour #face6e at the right. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

For each pixel (x, y):
- t = x / 255
- b = (M[y mod 4][x mod 4] + 0.5) / 16, with the matrix M = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]] (M[row][column])
- the pixel has colour #face6e when t > b, else colour #2c3a78

Change no other file. When the work is done, reply with the single word DONE.
`````

## c13_ellipse

`````text
The file /work/cover.png is a picture of 630 by 500 pixels. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Draw a filled ellipse of colour #ec824a. A pixel (x, y) is in the ellipse when
(x - 315)^2 * 14400 + (y - 250)^2 * 40000 <= 576000000.
Every pixel in the ellipse gets that colour. The other pixels do not change. Save the result to the same file.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c14_ink_count

`````text
The files /work/icons-a.png and /work/icons-b.png are two sheets of icons.

How many different colours do the two files use together? Count only the pixels that are fully opaque (alpha 255). Two pixels have the same colour when their red, green and blue values are equal. Change no file.

Reply with the number only.
`````

## c15_grid_report

`````text
The file /work/glyphs.png is a sheet of cells. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0.

Report the cell at column 3, row 1 as text: 16 lines of 16 characters, the top row first. Write a dot for a transparent pixel, and these letters for the colours: k = #141824, r = #be3c46, y = #face6e. Change no file.

Reply with the 16 lines only.
`````

## c16_layers_new

`````text
Create a layered sprite file at /work/badge.ase (the .ase format of Aseprite and LibreSprite): 16 by 16 pixels, RGB colour, one frame, with exactly two layers. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

The bottom layer has the name fill and holds grid A. The top layer has the name ink and holds grid B. Each character of a grid is one pixel, and the first line is the top row. A dot is a transparent pixel.
Legend: k = #141824, r = #be3c46, w = #f0f0ec, y = #face6e

Grid A (layer fill):
................
................
..rrr....rrr....
.rrwrr..rrrrr...
.rwrrrrrrrrrr...
.rrrrrrrrrrrr...
.rrrrrrrrrrrr...
..rrrrrrrrrr....
...rrrrrrrr.....
....rrrrrr......
.....rrrr.......
......rr........
................
................
................
................

Grid B (layer ink):
................
..kkk....kkk....
.k...k..k...k...
k.....kk.....k..
k............k..
k............k..
k............k..
.k..........k...
..k........k....
...k......k.....
....k....k......
.....k..k.......
......kk........
................
..y..........y..
................

Also save a flat PNG copy that shows both layers at /work/badge.png.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c17_layers_edit

`````text
The file /work/emblem.ase is a layered sprite (the .ase format of Aseprite and LibreSprite): 16 by 16 pixels, with the layers fill, ink and guide from bottom to top. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

1. On the layer ink, change every pixel of colour #4062ce to colour #141824.
2. Hide the layer guide. Do not delete it, and do not change its pixels.
3. Do not change the layer fill.
Save the result to the same file. Then save a flat PNG copy of the visible layers at /work/emblem.png.

Change no other file. When the work is done, reply with the single word DONE.
`````

## c18_alpha_cleanup

`````text
The file /work/sprites.png is a sheet of cells. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0. Some pixels are partly transparent (alpha between 1 and 254).

In the cell at column 4, row 0, make every partly transparent pixel fully transparent. Fully opaque pixels do not change. The other cells do not change: they keep their partly transparent pixels. Save the result to the same file.

Change no other file. When the work is done, reply with the single word DONE.
`````

## r01_icon_in_cell

`````text
The file /work/icons.png is a sheet of icons. Each cell is 16 by 16 pixels. The sheet has 8 columns and 2 rows, and columns and rows are counted from 0. The cell at column 3, row 1 is empty.

Draw an icon of a key in that cell. You choose the pixels. The icon must keep these rules:
1. No other cell changes.
2. Each pixel of the cell is fully opaque or fully transparent.
3. The icon uses only colours that the sheet has now.
4. The icon has 3, 4 or 5 colours.
5. The icon has at least 60 coloured pixels.
6. The outer ring of the cell stays transparent: the icon is inside the 14 by 14 pixels in the middle of the cell.
7. The icon is one shape: each coloured pixel touches another by a side or a corner, and no part is separate.
8. Each coloured pixel that has a transparent pixel on its left, right, upper or lower side has the colour #141824.

Save the result to the same file.

Change no other file. When the work is done, reply with the single word DONE.
`````

## r02_hat

`````text
The file /work/figure.png is a figure, 16 by 24 pixels. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque. The head of the figure starts at row 8 and covers the columns 5 to 10. The rows 0 to 7 are empty.

Draw a hat on the figure. You choose the pixels. The hat must keep these rules:
1. No pixel in the rows 8 to 23 changes.
2. Each pixel of the hat is fully opaque.
3. The hat uses only these colours: #141824, #be3c46, #face6e.
4. The hat has at least 24 pixels.
5. The hat is one shape: each pixel of it touches another by a side or a corner, and no part is separate.
6. The hat sits on the head: at least 4 of the pixels (5, 7) to (10, 7) belong to the hat.
7. The hat has a brim that is wider than the head: it has a pixel in a column from 0 to 4 and a pixel in a column from 11 to 15.
8. The hat is the same on the left and on the right: column x mirrors column 15 - x.

Save the result to the same file.

Change no other file. When the work is done, reply with the single word DONE.
`````

## r03_emblem

`````text
Create a new PNG file at /work/emblem.png: 24 by 24 pixels, transparent background. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Draw an emblem of a shield. You choose the pixels. The emblem must keep these rules:
1. Each pixel is fully opaque or fully transparent.
2. The emblem uses exactly these four colours, and it uses each of them: #141824, #2c3a78, #46aaf0, #f0f0ec.
3. The emblem has at least 200 coloured pixels.
4. The four corner pixels of the picture are transparent.
5. The emblem is one shape: each coloured pixel touches another by a side or a corner, and no part is separate.
6. The emblem is the same on the left and on the right: column x mirrors column 23 - x.
7. Each coloured pixel that has a transparent pixel, or the edge of the picture, on its left, right, upper or lower side has the colour #141824.
8. At most 40 of each 100 coloured pixels have the colour #141824.

Change no other file. When the work is done, reply with the single word DONE.
`````

## r04_tile

`````text
Create a new PNG file at /work/tile.png: 16 by 16 pixels. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Draw a ground tile of grass for a game. The tile repeats in each direction: the column after column 15 is column 0, and the row after row 15 is row 0. You choose the pixels. The tile must keep these rules:
1. Each pixel is fully opaque.
2. The tile uses exactly these three colours: #3cac60, #a0e868, #226e7e.
3. Each of the three colours has at least 40 pixels.
4. In a row, no more than 4 pixels in sequence have the same colour. The row repeats, so a sequence can go from column 15 to column 0.
5. In a column, no more than 4 pixels in sequence have the same colour. The column repeats, so a sequence can go from row 15 to row 0.

Change no other file. When the work is done, reply with the single word DONE.
`````

## r05_layered_badge

`````text
Create a layered sprite file at /work/badge.ase (the .ase format of Aseprite and LibreSprite): 20 by 20 pixels, RGB colour, one frame, with exactly two layers. The bottom layer has the name fill. The top layer has the name line. Both layers are visible. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque.

Draw a round badge with a star on it. You choose the pixels. The file must keep these rules:
1. The layer line has only pixels of the colour #141824.
2. The layer fill has no pixel of the colour #141824. It has 2 or 3 colours and at least 60 pixels.
3. Each pixel of each layer is fully opaque or fully transparent.
4. No pixel has colour on both layers.
5. The line closes the fill in: each pixel beside a fill pixel (left, right, upper, lower) has colour on one of the two layers, and no fill pixel is at the edge of the picture.

Also save a flat PNG copy that shows both layers at /work/badge.png.

Change no other file. When the work is done, reply with the single word DONE.
`````

## r06_fewer_colours

`````text
The file /work/scene.png is a picture, 24 by 24 pixels, with 12 colours. Some pixels are transparent.

Make a copy with fewer colours at /work/reduced.png. You choose which colours stay. The copy must keep these rules:
1. It has the same size, and the same pixels are transparent.
2. It has at most 5 colours.
3. Each of its colours is a colour of scene.png.
4. Each pixel has, of the colours that the copy uses, the colour that is nearest to that pixel's colour in scene.png. The distance of two colours is (r1 - r2)^2 + (g1 - g2)^2 + (b1 - b2)^2. If two colours are equally near, either is correct.

Do not change scene.png.

Change no other file. When the work is done, reply with the single word DONE.
`````

## r07_bounce

`````text
Create a new PNG file at /work/bounce.png: 64 by 16 pixels, transparent background. Pixel (0, 0) is the top left pixel: x goes right and y goes down. A colour written as #rrggbb is fully opaque. The picture is a sheet of 4 frames. Each frame is 16 by 16 pixels, and frame 0 is on the left.

Draw a ball that bounces: one ball in each frame. You choose the pixels. The sheet must keep these rules:
1. Each pixel is fully opaque or fully transparent.
2. The sheet has 2 or 3 colours.
3. Each frame has one shape, with at least 20 pixels, at least 5 pixels wide and at least 5 pixels high.
4. The ball is the same in each frame, pixel for pixel. Only its position changes.
5. The ball does not move sideways: its leftmost pixel has the same distance from the left edge of its frame in each frame.
6. The ball goes down and comes back: its top row in frame 1 is lower than in frame 0, its top row in frame 2 is lower than in frame 1, and its top row in frame 3 is the same as in frame 1.

Change no other file. When the work is done, reply with the single word DONE.
`````
