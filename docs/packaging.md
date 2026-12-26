# Local builds and archives

To use a binary archive, unpack the folder for your Linux CPU and run `./fx help` inside it. The executable contains the preset library. Keep the examples and their relative asset paths together when editing them. Keep the license and notice files with any redistributed binary.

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

These steps are for maintainers using a POSIX shell. Start in a clean source tree. Python 3.11+ with the standard library can make the source archive alone.

```sh
python3 tools/packaging.py --out dist/source
```

For a standalone executable, install the desired Rust target and fetch its locked dependencies once. This example uses AArch64. For x86-64 set `target=x86_64-unknown-linux-musl` instead.

```sh
target=aarch64-unknown-linux-musl
rustup target add "$target"
cargo fetch --locked --target "$target"
```

Keep the host linker available for build scripts. Use Rust's bundled linker for the musl binary and remap source paths in diagnostics. The separator in `CARGO_ENCODED_RUSTFLAGS` preserves spaces in directory names.

```sh
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\037%s' \
  "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" \
  "--remap-path-prefix=$PWD=/source")"
cargo build --workspace --release --offline --locked --target "$target"
python3 tools/packaging.py --out "dist/$target" \
  --binary "$target" "target/$target/release/fx"
```

Supply `--binary TARGET PATH` twice in one invocation to package both prebuilt targets with one source archive. The packager gets the workspace version from Cargo.toml. For binaries it reads offline Cargo metadata, cached crate notices and the matching rustup toolchain's standard library notices. Review the bundled musl 1.2.5 notice when changing toolchains.

Each invocation needs a new or empty output directory. The script checks local documentation links, rejects symlinked inputs and common private paths, checks the ELF architecture and dynamic dependencies, and normalizes archive order, ownership, modes and timestamps. Update its file allowlist for any new asset location. Inspect the actual contents and confirm they match the intended release inputs. A file check alone cannot establish which source produced a binary.

```sh
(cd "dist/$target" && sha256sum -c SHA256SUMS)
for file in "dist/$target"/*.tar.gz; do tar -tzf "$file"; done
```

Before distribution, rebuild from the extracted source, run the workspace tests and exercise each unpacked executable on its target or under a suitable emulator. Test `fx help` and the [first shot](../README.md#first-shot) from a different working directory with no encoder installed.
