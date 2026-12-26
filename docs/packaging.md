# Local builds and archives

## Run a Linux binary

Check the archive against the supplied `SHA256SUMS` and unpack the folder for your CPU. For example, with the AArch64 archive and checksums in the same directory, run the following. On x86-64, change `aarch64` to `x86_64`.

```sh
package=strikeframe-0.1.0-aarch64-unknown-linux-musl
grep "  $package.tar.gz$" SHA256SUMS | sha256sum -c -
tar -xzf "$package.tar.gz"
cd "$package"
./fx help
```

The executable contains the presets and both twelve-shot examples. To try the [quickstart](../README.md) from another directory, run `export PATH="$PWD:$PATH"` from the unpacked folder. Confirm `fx help` says Strikeframe. Keep editable scenes beside their assets. Keep the license and notices with any redistributed binary.

The binary runs offline on the CPU. Python, FFmpeg and Blender are optional. The included [reel](../showcase/README.md) and [game kit](../showcase/game-kit/README.md) are ready to use. Rebuilding the reel requires Python and FFmpeg. Use Blender for the [light rig exporter](blender-lights.md), the [compositor helper](blender.md) or to render the Blender entry in the comparison.

## Inspect the head-to-head

Both the source and Linux archives include the [silent clip](../showcase/duel.mp4), the editable [Strikeframe](../benchmarks/duel/fx/shot.fx) and [Blender](../benchmarks/duel/blender/shot.py) shots, their shared assets and both sets of lossless evidence.

The [original trial](../benchmarks/duel/README.md) records authoring and rendering on an [earlier build](../benchmarks/duel/results/environment.json). The [release repeat](../benchmarks/duel/REPEAT.md) measures rendering again with the same two shots after a batch scheduling fix. Compare the AArch64 executable's SHA-256 with `fx_sha256` in the [repeat environment](../benchmarks/duel/repeat/environment.json).

To check the evidence without rendering, follow the [Python setup](../benchmarks/duel/operator.md#prerequisites), then run these commands from the unpacked root.

```sh
sha256sum -c benchmarks/duel/SHA256SUMS
python benchmarks/duel/verify.py benchmarks/duel/results
python benchmarks/duel/verify.py benchmarks/duel/repeat
```

## Build from source

Run these commands at the source root with current stable Rust, Cargo and the host's usual C linker.

```sh
cargo build --release --locked
./target/release/fx help
```

The source archive includes all six local crates and one Cargo.lock. Cargo downloads registry dependencies on first use. To prepare for offline builds, run `cargo fetch --locked --target "$(rustc -vV | sed -n 's/^host: //p')"` while connected. Afterward, add `--offline` to the build and test commands. Leave Cargo's registry cache in place.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

The tests include the CLI, integration suites and Rustdoc examples. To exercise the optional external codecs, supply a compatible FFmpeg on PATH or via `FX_FFMPEG` and run `cargo test --locked --offline -p strike-media -- --ignored`.

## Make a local release

Start in a clean source tree with a POSIX shell and Python 3.11+ (standard library). Use a new or empty output directory each time. First test the file rules and take a source snapshot.

```sh
python3 tests/test_packaging.py
python3 tools/packaging.py --out dist/source
mkdir "release tree"
tar -xzf dist/source/*-source.tar.gz --strip-components=1 -C "release tree"
cd "release tree"
```

Run the workspace checks above inside the snapshot. Install the desired Rust target and fetch its locked dependencies once. This example uses AArch64. For x86-64 set `target=x86_64-unknown-linux-musl` instead.

```sh
target=aarch64-unknown-linux-musl
rustup target add "$target"
cargo fetch --locked --target "$target"
```

Keep the host linker available for build scripts. For a close match to the AArch64 release repeat, use Rust and Cargo 1.101.0 on AArch64 Linux, Rust's bundled linker and a fresh target directory beside the source tree. The separator in `CARGO_ENCODED_RUSTFLAGS` preserves spaces in directory names. Other toolchains or hosts may produce different bytes.

```sh
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
export CARGO_BUILD_JOBS=2
export CARGO_TARGET_DIR="$(cd .. && pwd -P)/release-target"
unset RUSTFLAGS
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\037%s\037%s' \
  "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" \
  "--remap-path-prefix=$CARGO_TARGET_DIR=/build/target" \
  "--remap-path-prefix=$(pwd -P)=/build/tree")"
cargo build --workspace --release --offline --locked --target "$target"
python3 tools/packaging.py --out "dist/$target" \
  --binary "$target" "$CARGO_TARGET_DIR/$target/release/fx"
cmp ../dist/source/*-source.tar.gz "dist/$target/"*-source.tar.gz
(cd "dist/$target" && sha256sum -c SHA256SUMS)
for file in "dist/$target"/*.tar.gz; do tar -tzf "$file"; done
```

Supply `--binary TARGET PATH` twice in one invocation to package both targets with one source archive. The packager gets the workspace version from Cargo.toml. For binaries it reads offline Cargo metadata for that target, cached crate notices and the matching Rust toolchain's standard library notices. Review the bundled musl 1.2.5 notice when changing toolchains.

## Review the contents

- The packager reads files on disk, including untracked changes. Keep private notes, local credentials, test runs and unfinished work outside the input folders.
- Markdown guides under `docs/`, scenes and GLB models in example subfolders, plans, batches, OBJ models, scene templates and example READMEs are discovered by file type. List each top-level preset explicitly in `COMMON` because the build embeds every top-level `.fx` file. List new preview media, WAV or PNG inputs and helper scripts there too.
- Name each comparison file explicitly in `COMMON`. Keep both evidence folders intact, including separate regular files when the two proofs match. Leave scratch renders, raw process logs and local launchers out of the archives.
- Check the file lists against your intended sources. The script rejects symlinks, hidden inputs, common private paths, some credential patterns, broken local documentation links, mismatched ELF architectures and dynamic dependencies. It cannot catch every secret or establish which source produced a binary.
- Exercise each unpacked executable on its target or under a suitable emulator. Run `fx help` and the quickstart from a different directory with no encoder installed. Open the inspection sheet and listen to the mix before distribution.
