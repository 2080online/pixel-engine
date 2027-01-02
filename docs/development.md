# Development

How to build and test the engine. The benchmark has its own page, [benchmark.md](benchmark.md), and so do the release steps, [release.md](release.md). The behaviour that the engine shares with LibreSprite, and where it differs, is in [libresprite-compatibility.md](libresprite-compatibility.md).

## Source layout

- `sprite`: a sprite with layers, cels, frames, tags and a palette, as an `.ase` file has.
- `ase`: reads and writes `.ase` files as LibreSprite does, and keeps what later Aseprite versions write.
- `png_io`: reads each PNG as 8-bit RGBA and writes 8-bit RGBA or RGB.
- `flatten`: one picture from the visible layers of a frame.
- `blend`: the blend modes, with LibreSprite's arithmetic.
- `tools`: the drawing tools and the selection tools of LibreSprite (lines, ellipses, polygons, brushes, flood fill, inks), pixel for pixel.
- `script`: runs a JavaScript script on QuickJS. The objects are those of LibreSprite's script API.
- `view`, `show`: the larger picture, the text grid and the documentation that an agent gets.
- `access`, `paths`: the folders that a script can use, and the paths of a script on each system.
- `mcp` (in the binary): the MCP server.

## MCP server

The MCP server is the engine's own code (`src/mcp.rs`, with `serde_json` only), not the Rust MCP SDK. It speaks the protocol revisions with the `initialize` handshake, 2024-11-05 to 2025-11-25. A client of a later revision gets "method not found" for `server/discover`, and then uses `initialize`: Claude Code shows such a server as `protocolEra: legacy`. A wrong argument is a tool result with the error flag and a sentence that names the argument; an unknown tool or method is a JSON-RPC error. Each `tools/call` runs on its own thread, so `ping` has an answer while a script runs. A cancelled call gets no answer.

The description of `run_script` has the core calls, so that an agent can write its first script with no `get_docs` call. It is about 2,500 characters. It has each engine name that the benchmark's 18 reference scripts use, and the names that the agents of the baseline used most.

## Tests

```bash
cargo test
# With the LibreSprite stack as the reference: the binary, and the source folder of its MCP server.
PIXEL_ENGINE_LIBRESPRITE=/path/to/libresprite PIXEL_ENGINE_LIBRESPRITE_MCP=/path/to/libresprite-mcp \
  PIXEL_ENGINE_REQUIRE_LIBRESPRITE=1 cargo test
# More random sprites through LibreSprite (the default is 60).
PIXEL_ENGINE_LIBRESPRITE=/path/to/libresprite PIXEL_ENGINE_SPRITES=400 cargo test --test libresprite
# The MCP server with the Python MCP client.
cargo build --release && uv run --no-project --with 'mcp<2' python tests/mcp_client.py
```

- `tests/script_libresprite.rs`: 11 scripts run in the LibreSprite MCP server's wrapper and in the engine. The printed text and each saved file must be equal (a PNG by its pixels, an `.ase` file by its layers, cels and frames).
- `tests/tools_libresprite.rs`: random tool and selection calls from a seed, 40 scripts of 60 calls, run in the LibreSprite MCP server's wrapper and in the engine; and the calls of a drawing kit. More seeds: `PIXEL_ENGINE_SEEDS=1-3000 cargo test --release --test tools_libresprite -- --ignored`.
- `tests/script_errors.rs`: one test for each error case.
- `tests/cli_and_mcp.rs`: the command line, the MCP server over its input and output, and each script of the documentation. One test reads the members of each engine object from the engine itself: the reference must have each member, and each `object.member` in the tool descriptions, the guide, the reference and the examples must be a real member.
- `tests/access.rs`: the limit of `--allow`: each file call outside and inside the folders, `..`, links, the many names of a file on Windows, a wrong folder, and the command line. `tests/cli_and_mcp.rs` has the same limit through the MCP server.
- `tests/libresprite.rs`, `tests/formats.rs`: the file formats.
- `tests/aseprite_files.rs`: what Aseprite writes and LibreSprite does not: indexed and grey-scale files, groups, slices, and the data that the engine keeps as bytes. Its files come from a small writer in the test. `PIXEL_ENGINE_ASE_FILES=/path/to/folder cargo test --test aseprite_files -- --nocapture` also reads and writes each `.ase` and `.aseprite` file of a folder and compares the two sprites.
- `tests/licences.rs`: each package of `Cargo.lock` that a build uses has a licence that is compatible with GPLv2. It reads `cargo metadata --offline`, so the packages must be on disk (a build puts them there).
- `tests/notices.rs`: `THIRD-PARTY-NOTICES.md` is the same as a new one made from `cargo metadata` and the package sources. It lists the packages that a normal build links on any platform (no build scripts, no procedural macros), uses the MIT licence where a package offers it, and checks that each text is the text of its licence. It needs each package of `Cargo.lock` on disk (`cargo fetch --locked`).
- `tests/readers.rs`: the PNG and `.ase` readers on mutations of valid files (an edge value in a size, a count or a type; a cut; a removed or a repeated piece; PNG files with right CRCs again) and on files that claim a size they do not have. Each read gives a sprite or an error, with no panic. An allocator in the test sees each request for memory: none is larger than one picture of the limit and 1 MiB. Stable Rust, no new dependency. More cases: `PIXEL_ENGINE_MUTATIONS=200000 cargo test --release --test readers` (about 45 s). On the code before the checks, it fails at about the 900th case for each format.

Without the two variables the tests that need the LibreSprite stack print "skipped" and pass.

The fuzz targets for the file readers and the other inputs are in [fuzz/README.md](../fuzz/README.md).

## Linux

Built and tested on 2026-12-08 at engine commit `51f6889`, in containers of the official image `rust:1.100-bookworm` (Debian 12) on the Mac, for `linux/arm64` and for `linux/amd64` (emulated).

```bash
docker run --rm --platform linux/amd64 -v "$PWD":/src:ro -v /tmp/pe-target:/out -e CARGO_TARGET_DIR=/out -w /src rust:1.100-bookworm \
  sh -c 'cargo build --release --locked && cargo test --release --locked'
```

| | arm64 | x86-64 |
| --- | --- | --- |
| `cargo test --release` | 87 of 87 pass | 87 of 87 pass |
| A UI kit build of a game project (`.ase`, PNG, two presets) | The same bytes as on the Mac | The same bytes as on the Mac |
| System libraries | glibc 2.35 or newer, `libm`, `libgcc_s` | The same |

- The tests that compare with LibreSprite print "skipped" on Linux and pass: no LibreSprite binary is there. These are the tests of `tests/libresprite.rs`, `tests/script_libresprite.rs` and `tests/tools_libresprite.rs`.
- The MCP server is tested on Linux by `tests/cli_and_mcp.rs`. The Python MCP client and the benchmark did not run on Linux.
- A cloud session ran the engine on 2026-12-08: a cloud container, Linux x86-64, rustc 1.97.0, commit `7904b4e`. `cargo build --release` took 50 s. `cargo test --release` gave 87 passed, 0 failed, 1 ignored. A Python MCP client on `pixel-engine mcp --allow <scratch>` got the three tools, a saved sprite with its picture from `run_script`, a picture from `view_sprite`, the error for a missing folder, the error for a path outside the folder with no file written, and text from `get_docs`.
- So the engine builds with Rust 1.97.0 as well as 1.100.
- The binaries are in `dist/`, which is not in the repository.

## Windows

The engine builds with the MSVC toolchain (`x86_64-pc-windows-msvc`). CI builds and tests it on Windows Server 2025, the same system that makes the release binary. The tests that compare with LibreSprite print "skipped" there and pass.

Windows gives one file many names, and the folder limit must see through each of them. `src/paths.rs` turns the path of a script into the one path that Windows opens, before the check and before the use. These cases have tests in `src/paths.rs`, `src/access.rs` and `tests/access.rs`:

- `\` and `/`, a drive letter in either case, `\\?\C:\...`, `..`, dots and spaces at the end of a name, and junctions.
- A path with a drive and no separator (`C:a.png`) is an error. It is what `'C:\a.png'` becomes in a JavaScript string, and Windows would read it from the current folder of the drive.
- A path on another computer (`\\server\share`) is refused before the engine looks for it, unless an allowed folder is on that share. To look for it, Windows would sign in to that computer as the user.
- Device names (`NUL`, `COM1`, `\\.\`) and a `:` in a file name are errors.

The engine prints Windows paths with `/`, so that a path from a result can go into the next script as it is. `.gitattributes` keeps LF line ends in a checkout on Windows, because the binary contains the documentation.

The binary links to the Microsoft C++ runtime as a DLL and does not contain it. See [release.md](release.md) for the reason.

## Limits of a file that the engine reads

Each check is made before memory is reserved, because the header of a file can claim any size:

- One picture (a PNG file, a cel, the canvas of an `.ase` sprite): 65,535 pixels on a side and 2^28 pixels (268,435,456) in all, which is 1 GiB of RGBA.
- The cels of one `.ase` file together: 2^28 pixels. Linked cels do not count. A small compressed file can claim many large cels, so the limit of one picture is not enough. LibreSprite has no such limit.
- Still possible: a file of a few bytes can reserve up to 1 GiB for one picture before the reader finds that the data is short. The memory is reserved and not used.
