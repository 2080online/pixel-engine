# Fuzz targets

`cargo-fuzz` targets for the inputs that the engine reads from a file or from an agent. Each input must give a
result or an error: never a panic, a hang or a request for more memory than the engine's limit of one picture.

| Target | Input | Also checks |
| - | - | - |
| `ase` | `.ase` file bytes (`ase::read_ase`) | each frame flattens; a valid sprite writes and reads again with the same pixels, and a second write gives the same bytes |
| `ase_edit` | 24 bytes that select the edits of a script, then `.ase` file bytes (`script::Session`) | the edits, the save and the undo: what a save makes can be read, and the undo of each edit gives the first file |
| `png` | PNG file bytes (`png_io::read_png_alpha`) | the picture writes and reads again with the same pixels. Each input is read a second time with correct chunk CRCs, so that mutations pass the CRC check |
| `check_rules` | JSON rules for `check` (`check::run`) | the report makes its text and JSON. A named file is one fixed sprite or an error: no real file is read |
| `base64` | text for `base64::decode` | bytes encode and decode to the same bytes |
| `docs` | `get_docs` topic and section (`show::docs`) | — |

The MCP server's line reader is in the binary, not in the library: `src/mcp.rs` tests it (`read_line`).
The script engine (QuickJS) is not a target.

## Run

A nightly toolchain and `cargo install cargo-fuzz`. From the repository's root:

```bash
cargo +nightly run --release --manifest-path fuzz/Cargo.toml --bin make_seeds -- /tmp/corpus
cargo +nightly fuzz run --fuzz-dir fuzz ase /tmp/corpus/ase -- \
  -max_total_time=3600 -timeout=10 -rss_limit_mb=4096 -malloc_limit_mb=1025
```

`cargo +nightly fuzz run -s none` has no address sanitizer: it runs `ase_edit` about ten times as fast, and it does
not see a request for too much memory. `TMPDIR=/dev/shm` keeps the files of `ase_edit` in memory on Linux.

`-malloc_limit_mb=1025`: the largest picture (2^28 pixels, RGBA) and 1 MiB. A larger request is a finding.
`make_seeds` writes `.ase` files of the tests' random sprites, PNG files of each colour type and bit depth, rule
sets and topics. The corpora are not in the repository.
