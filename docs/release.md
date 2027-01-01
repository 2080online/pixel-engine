# Release steps

Each binary release publishes the corresponding source of that exact binary, beside it. The `main` branch is not the source of a release.

## Why

pixel-engine is GPL-2.0-only. Section 3 of the licence lets a binary go out only with its complete source, or with a written offer of it. This project uses section 3(a), with its last paragraph: the source is offered from the same place as the binary. No written offer is made, so no offer must be kept open for three years.

"Complete source code" in section 3 is the source of each module that the binary contains, and the scripts that control the build. The binary contains the Rust packages of `Cargo.lock`, so the source archive holds them too (`cargo vendor`). A person with open-source licensing experience should confirm this reading (see "Open questions").

The Windows binary links to the Microsoft Visual C++ runtime as a DLL (`VCRUNTIME140.dll`), and the archive does not contain that DLL. The Free Software Foundation's questions and answers about version 2 of the licence say that such a link is permitted, under the exception in section 3 for what comes with the compiler or the system. A static link (`+crt-static`) would put Microsoft's code into the binary, which that answer does not cover.

## Steps

`X.Y.Z` is the version in `Cargo.toml`. Do steps 1 to 3 by hand in the release repository, on a clean tree, then push the tag. The push starts the workflow `.github/workflows/release.yml`, which does steps 4 to 8 on GitHub's runners and makes a draft release with each file. Read the draft, test a binary from it, correct the notes if needed and publish it (steps 9 and 10).

To test a commit before its tag, start the workflow by hand ("Run workflow" on its page). That run makes and proves each file and makes no release.

The commands of steps 4 to 8 are here so that a release can also be made with no workflow, and so that a reader can see what the workflow does.

1. Check the state: `git status` is clean, `Cargo.toml` has `version = "X.Y.Z"`, the download commands in the README's "Install" section name `X.Y.Z`, CI is green on the commit.
2. Update the notices: `PIXEL_ENGINE_WRITE_NOTICES=1 cargo test --release --locked --test notices`, then `cargo test --release --locked`. Commit a change, if there is one.
3. Tag the commit: `git tag -a vX.Y.Z -m "pixel-engine X.Y.Z"`. Each binary of the release is built from this tag, and from nothing else.
4. Make the source archive from the tag, with the packages. The `tar` options are GNU tar; on macOS use `gtar` (Homebrew `gnu-tar`). They make the archive the same on each run:

   ```bash
   rm -rf /tmp/pe-src && git worktree add /tmp/pe-src vX.Y.Z
   cd /tmp/pe-src
   mkdir -p .cargo
   cargo vendor --locked vendor > .cargo/config.toml
   tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="$(git log -1 --format=%cI)" \
       --transform 's,^\.,pixel-engine-X.Y.Z,' --exclude=./.git \
       -czf /tmp/pixel-engine-X.Y.Z-src.tar.gz .
   cd - && git worktree remove --force /tmp/pe-src
   ```

5. Prove the archive: unpack it in an empty folder, then `cargo build --release --locked --offline` and `cargo test --release --locked --offline`. Both must pass with no network.
6. Build each binary from the tag (`cargo build --release --locked`): macOS arm64, Linux arm64 and x86-64 in the `rust:1.100-bookworm` containers (see [development.md](development.md), section "Linux"), and Windows x86-64 with the MSVC toolchain. The macOS binary is not signed with a Developer ID and is not notarised, and the Windows binary is not signed, so the README tells a user how to download each.
7. Pack each binary with `LICENSE`, `NOTICE.md` and `THIRD-PARTY-NOTICES.md` from the tag: `pixel-engine-X.Y.Z-<target>.tar.gz`, or `.zip` for Windows.
8. Write `SHA256SUMS` for each archive: `shasum -a 256 pixel-engine-X.Y.Z-* > SHA256SUMS`.
9. Publish one GitHub release for the tag `vX.Y.Z`, with each binary archive, the source archive and `SHA256SUMS`. The notes of the release name the tag and its commit, and say: "The corresponding source of these binaries is `pixel-engine-X.Y.Z-src.tar.gz` on this page."
10. Keep the source archive on the release for as long as its binaries are on it. Never remove the source archive alone.

GitHub adds its own "Source code" archives to each release. They have no `vendor/` folder, so they are not the corresponding source.

## Open questions

A person with open-source licensing experience has not yet confirmed these two points. The first release went out on the safe reading of each, and the steps change if an answer requires it.

1. Must the source archive hold the source of the Rust packages (step 4), or is a reference to their public source enough? Step 4 holds them, which is the safe reading.
2. Is section 3(a) with the same download page enough, with no written offer (section 3(b))?
