# Third-party notices

pixel-engine is under the GPL version 2 only (`LICENSE`, `NOTICE.md`). The binary also contains the Rust packages below, and the C source that one of them bundles. Their licences are compatible with the GPL version 2. Each requires that its notice goes with each copy of the binary: ship this file with `LICENSE` and `NOTICE.md`.

`tests/notices.rs` makes this file from `Cargo.lock` and fails when it is out of date. To write it again: `PIXEL_ENGINE_WRITE_NOTICES=1 cargo test --release --locked --test notices`. Do not edit it by hand.

A package with more than one licence (`MIT OR Apache-2.0`) is used under the licence in the column "Used under". The column "Authors" is the `authors` field of the package's Cargo manifest: metadata, not a statement of the copyright holders. Where a licence text names no holder, the section "Copyright holders" gives the holders that the upstream sources name.

## Packages (25)

| Package | Version | Licence | Used under | Authors | Source |
| - | - | - | - | - | - |
| adler2 | 2.0.1 | `0BSD OR MIT OR Apache-2.0` | MIT | Jonas Schievink <jonasschievink@gmail.com>, oyvindln <oyvindln@users.noreply.github.com> | https://github.com/oyvindln/adler2 |
| allocator-api2 | 0.2.22 | `MIT OR Apache-2.0` | MIT | Zakarum <zaq.dev@icloud.com> | https://github.com/zakarumych/allocator-api2 |
| bitflags | 2.13.2 | `MIT OR Apache-2.0` | MIT | The Rust Project Developers | https://github.com/bitflags/bitflags |
| cfg-if | 1.0.5 | `MIT OR Apache-2.0` | MIT | Alex Crichton <alex@alexcrichton.com> | https://github.com/rust-lang/cfg-if |
| crc32fast | 1.5.6 | `MIT OR Apache-2.0` | MIT | Sam Rijs <srijs@airpost.net>, Alex Crichton <alex@alexcrichton.com> | https://github.com/srijs/rust-crc32fast |
| equivalent | 1.0.3 | `Apache-2.0 OR MIT` | MIT | - | https://github.com/indexmap-rs/equivalent |
| fdeflate | 0.3.7 | `MIT OR Apache-2.0` | MIT | The image-rs Developers | https://github.com/image-rs/fdeflate |
| flate2 | 1.1.11 | `MIT OR Apache-2.0` | MIT | Alex Crichton <alex@alexcrichton.com>, Josh Triplett <josh@joshtriplett.org> | https://github.com/rust-lang/flate2-rs |
| foldhash | 0.2.0 | `Zlib` | Zlib | Orson Peters <orsonpeters@gmail.com> | https://github.com/orlp/foldhash |
| hashbrown | 0.17.2 | `MIT OR Apache-2.0` | MIT | - | https://github.com/rust-lang/hashbrown |
| itoa | 1.0.19 | `MIT OR Apache-2.0` | MIT | David Tolnay <dtolnay@gmail.com> | https://github.com/dtolnay/itoa |
| memchr | 2.8.4 | `Unlicense OR MIT` | MIT | Andrew Gallant <jamslam@gmail.com>, bluss | https://github.com/BurntSushi/memchr |
| miniz_oxide | 0.8.9 | `MIT OR Zlib OR Apache-2.0` | MIT | Frommi <daniil.liferenko@gmail.com>, oyvindln <oyvindln@users.noreply.github.com>, Rich Geldreich richgel99@gmail.com | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| miniz_oxide | 0.9.1 | `MIT OR Zlib OR Apache-2.0` | MIT | Frommi <daniil.liferenko@gmail.com>, oyvindln <oyvindln@users.noreply.github.com>, Rich Geldreich richgel99@gmail.com | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| png | 0.18.1 | `MIT OR Apache-2.0` | MIT | The image-rs Developers | https://github.com/image-rs/image-png |
| relative-path | 2.0.4 | `MIT OR Apache-2.0` | MIT | John-John Tedro <udoprog@tedro.se> | https://github.com/udoprog/relative-path |
| rquickjs | 0.15.0 | `MIT` | MIT | Mees Delzenne <mees.delzenne@gmail.com>, K. <kayo@illumium.org> | https://github.com/DelSkayn/rquickjs.git |
| rquickjs-core | 0.15.0 | `MIT` | MIT | Mees Delzenne <mees.delzenne@gmail.com>, K. <kayo@illumium.org> | https://github.com/DelSkayn/rquickjs.git |
| rquickjs-sys | 0.15.0 | `MIT` | MIT | Mees Delzenne <mees.delzenne@gmail.com> | https://github.com/DelSkayn/rquickjs.git |
| serde | 1.0.229 | `MIT OR Apache-2.0` | MIT | Erick Tryzelaar <erick.tryzelaar@gmail.com>, David Tolnay <dtolnay@gmail.com> | https://github.com/serde-rs/serde |
| serde_core | 1.0.229 | `MIT OR Apache-2.0` | MIT | Erick Tryzelaar <erick.tryzelaar@gmail.com>, David Tolnay <dtolnay@gmail.com> | https://github.com/serde-rs/serde |
| serde_json | 1.0.157 | `MIT OR Apache-2.0` | MIT | - | https://github.com/serde-rs/json |
| simd-adler32 | 0.3.10 | `MIT` | MIT | Marvin Countryman <me@maar.vin> | https://github.com/mcountryman/simd-adler32 |
| zlib-rs | 0.6.9 | `Zlib` | Zlib | - | https://github.com/trifectatechfoundation/zlib-rs |
| zmij | 1.0.23 | `MIT` | MIT | David Tolnay <dtolnay@gmail.com> | https://github.com/dtolnay/zmij |

## Copyright holders

These packages ship a licence text that names no copyright holder, or are ports of other code. The lines below go with their licence texts. They were checked against the upstream repositories on 2026-12-12.

### adler2 2.0.1

```text
Copyright (C) Jonas Schievink <jonasschievink@gmail.com>
```

The line of adler2's own `LICENSE-0BSD`. adler2 is a fork of the archived `adler` crate, whose `LICENSE-0BSD` has the same line. The changes since the fork are by oyvindln (Cargo authors), who adds no copyright line.

### allocator-api2 0.2.22

```text
Copyright (c) Zakarum and the allocator-api2 contributors
Copyright (c) The Rust Project Contributors
```

Upstream names no holder; the first line uses the Cargo authors. The crate mirrors the unstable allocator API of Rust's standard library, and its `Box` and `Vec` modules carry the standard library's text, so the second line is that of Rust's `COPYRIGHT` file.

### equivalent 1.0.3

```text
Copyright (c) 2016--2023 the contributors of indexmap-rs/equivalent
```

The licence text has the years and no name. Upstream names no holder and the Cargo manifest has no authors. The holders are the contributors of the repository.

### fdeflate 0.3.7

```text
Copyright (c) The image-rs Developers
```

Upstream names no holder; this is the Cargo authors field.

### itoa 1.0.19

```text
Copyright (c) David Tolnay
Copyright (c) The Rust Project Contributors
```

Upstream names no holder; the first line uses the Cargo authors. The README says that the code comes from Rust's libcore (`core/src/fmt/num.rs`), so the second line is that of Rust's `COPYRIGHT` file.

### serde 1.0.229

```text
Copyright (c) Erick Tryzelaar, David Tolnay and the serde contributors
```

Upstream names no holder; this uses the Cargo authors.

### serde_core 1.0.229

```text
Copyright (c) Erick Tryzelaar, David Tolnay and the serde contributors
```

Upstream names no holder; this uses the Cargo authors of serde, from whose repository it comes.

### serde_json 1.0.157

```text
Copyright (c) Erick Tryzelaar, David Tolnay and the serde_json contributors
```

Upstream names no holder. The package's Cargo authors are empty; this uses the authors in the repository's `Cargo.toml`.

### zlib-rs 0.6.9

```text
(C) 2024 Trifecta Tech Foundation
(C) 1995-2024 Jean-loup Gailly and Mark Adler
```

The licence text names Trifecta Tech Foundation. The README says that zlib-rs is heavily based on zlib and zlib-ng (both Zlib licence); the second line is that of zlib-ng's `LICENSE.md`. The Zlib licence requires its notice in source copies only; this line is an acknowledgement.

### zmij 1.0.23

```text
Copyright (c) 2025 Victor Zverovich
Copyright (c) David Tolnay
```

Upstream's `LICENSE-MIT` has no copyright line. The README says that the crate is a line-by-line port of Victor Zverovich's C++ zmij, whose MIT `LICENSE` has the first line. The second line is the author of the port (Cargo authors).

## Licence texts

### 1. MIT, from adler2 2.0.1, `LICENSE-MIT`

Used by: adler2 2.0.1, allocator-api2 0.2.22, itoa 1.0.19, serde 1.0.229, serde_core 1.0.229, serde_json 1.0.157, zmij 1.0.23.

```text
Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### 2. MIT, from bitflags 2.13.2, `LICENSE-MIT`

Used by: bitflags 2.13.2, relative-path 2.0.4.

```text
Copyright (c) 2014 The Rust Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### 3. MIT, from cfg-if 1.0.5, `LICENSE-MIT`

Used by: cfg-if 1.0.5.

```text
Copyright (c) 2014 Alex Crichton

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### 4. MIT, from crc32fast 1.5.6, `LICENSE-MIT`

Used by: crc32fast 1.5.6.

```text
MIT License

Copyright (c) 2018 Sam Rijs, Alex Crichton and contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### 5. MIT, from equivalent 1.0.3, `LICENSE-MIT`

Used by: equivalent 1.0.3.

```text
Copyright (c) 2016--2023

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### 6. MIT, from fdeflate 0.3.7, `LICENSE-MIT`

Used by: fdeflate 0.3.7.

```text
MIT License

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### 7. MIT, from flate2 1.1.11, `LICENSE-MIT`

Used by: flate2 1.1.11.

```text
Copyright (c) 2014-2026 Alex Crichton

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### 8. Zlib, from foldhash 0.2.0, `LICENSE`

Used by: foldhash 0.2.0.

```text
Copyright (c) 2024 Orson Peters

This software is provided 'as-is', without any express or implied warranty. In
no event will the authors be held liable for any damages arising from the use of
this software.

Permission is granted to anyone to use this software for any purpose, including
commercial applications, and to alter it and redistribute it freely, subject to
the following restrictions:

1. The origin of this software must not be misrepresented; you must not claim
    that you wrote the original software. If you use this software in a product,
    an acknowledgment in the product documentation would be appreciated but is
    not required.

2. Altered source versions must be plainly marked as such, and must not be
    misrepresented as being the original software.

3. This notice may not be removed or altered from any source distribution.
```

### 9. MIT, from hashbrown 0.17.2, `LICENSE-MIT`

Used by: hashbrown 0.17.2.

```text
Copyright (c) 2016 Amanieu d'Antras

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### 10. MIT, from memchr 2.8.4, `LICENSE-MIT`

Used by: memchr 2.8.4.

```text
The MIT License (MIT)

Copyright (c) 2015 Andrew Gallant

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

### 11. MIT, from miniz_oxide 0.8.9, `LICENSE-MIT.md`

Used by: miniz_oxide 0.8.9, miniz_oxide 0.9.1.

```text
MIT License

Copyright 2013-2014 RAD Game Tools and Valve Software
Copyright 2010-2014 Rich Geldreich and Tenacious Software LLC
Copyright (c) 2017 Frommi
Copyright (c) 2017-2024 oyvindln

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### 12. MIT, from png 0.18.1, `LICENSE-MIT`

Used by: png 0.18.1.

```text
Copyright (c) 2015 nwin

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### 13. MIT, from rquickjs 0.15.0, `LICENSE`

Used by: rquickjs 0.15.0, rquickjs-core 0.15.0, rquickjs-sys 0.15.0.

```text
MIT License

Copyright (c) 2020 Mees Delzenne
Copyright (c) 2025 Rquickjs Contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### 14. QuickJS-NG, the C source of the script engine, from rquickjs-sys 0.15.0, `quickjs/LICENSE`

Used by: rquickjs-sys 0.15.0.

```text
The MIT License (MIT)
 
Copyright (c) 2017-2026 Fabrice Bellard
Copyright (c) 2017-2024 Charlie Gordon
Copyright (c) 2023-2026 Ben Noordhuis
Copyright (c) 2023-2026 Saúl Ibarra Corretgé

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL
THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

### 15. MIT, from simd-adler32 0.3.10, `LICENSE.md`

Used by: simd-adler32 0.3.10.

```text
MIT License

Copyright (c) [2021] [Marvin Countryman]

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### 16. Zlib, from zlib-rs 0.6.9, `LICENSE`

Used by: zlib-rs 0.6.9.

```text
(C) 2024 Trifecta Tech Foundation 

This software is provided 'as-is', without any express or implied
warranty. In no event will the authors be held liable for any damages
arising from the use of this software.

Permission is granted to anyone to use this software for any purpose,
including commercial applications, and to alter it and redistribute it
freely, subject to the following restrictions:

1. The origin of this software must not be misrepresented; you must not
   claim that you wrote the original software. If you use this software
   in a product, an acknowledgment in the product documentation would be
   appreciated but is not required.

2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.

3. This notice may not be removed or altered from any source distribution.
```
