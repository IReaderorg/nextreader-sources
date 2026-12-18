# NextReader Sources

External Rust WebAssembly (`.wasm`) novel sources for **NextReader**.

Every source in this repository compiles once to `wasm32-unknown-unknown` (ABI v1) and runs identically on **Android, iOS, Windows, macOS, and Linux** inside NextReader's pure-Rust `wasmi` sandbox.

## Add This Repository in NextReader

In NextReader, open **Sources → Add source** (or **Sources → Repositories**) and enter:

```text
https://raw.githubusercontent.com/IReaderorg/nextreader-sources/repo/index.min.json
```

NextReader downloads `index.min.json`, verifies ABI v1 and exact SHA-256 digests, and prompts you to approve each source's website origins before installing.

## Repository Layout

```text
sdk/                       # NextReader Source SDK (ABI v1)
templates/
  simple_html/             # Reusable CSS-selector template for standard HTML sites
sources/
  en/
    testsource/            # Dummy source for offline/online NextReader verification
      Cargo.toml
      source.toml          # Source metadata (id, version, origins, cover_origins, nsfw)
      src/lib.rs
tools/
  build_repo.py            # Compiles all sources, runs wasm-opt -Oz, writes repo/
  new_source.py            # Scaffolds a new source in one command
.github/workflows/
  ci.yml                   # Format, clippy (wasm32), and build verification on PRs
  publish-repo.yml         # Compiles all sources and publishes repo/ to the `repo` branch
```

## Quick Start for Contributors

Only **Rust** (`rustup` automatically installs `1.98.1` + `wasm32-unknown-unknown`) and **Python 3.11+** are required.

### 1. Scaffold a new source

```sh
python tools/new_source.py en mysite "My Site" https://mysite.example
```

Edit `sources/en/mysite/src/lib.rs` and `sources/en/mysite/source.toml` (and optionally add `icon.png`).

### 2. Build the repository locally into `repo/`

```sh
python tools/build_repo.py
```

This compiles every crate under `sources/*/*` to `wasm32-unknown-unknown --release`, optimizes with `wasm-opt -Oz` (if installed), computes SHA-256 digests, and writes:

- `repo/wasm/<id>.wasm`
- `repo/icons/<id>.png`
- `repo/index.json` and `repo/index.min.json`

### 3. Test a compiled `.wasm` source locally using NextReader's CLI

From a sibling `NextReader` checkout:

```sh
cargo run --manifest-path ../NextReader/engine/source_cli/Cargo.toml -- inspect repo/wasm/org.nextreader.testsource.wasm
cargo run --manifest-path ../NextReader/engine/source_cli/Cargo.toml -- popular repo/wasm/org.nextreader.testsource.wasm https://testsource.nextreader.dev 1
cargo run --manifest-path ../NextReader/engine/source_cli/Cargo.toml -- search repo/wasm/org.nextreader.testsource.wasm https://testsource.nextreader.dev lantern 1
cargo run --manifest-path ../NextReader/engine/source_cli/Cargo.toml -- details repo/wasm/org.nextreader.testsource.wasm https://testsource.nextreader.dev https://testsource.nextreader.dev/book/lanterns-of-the-salt-sea
cargo run --manifest-path ../NextReader/engine/source_cli/Cargo.toml -- chapters repo/wasm/org.nextreader.testsource.wasm https://testsource.nextreader.dev https://testsource.nextreader.dev/book/lanterns-of-the-salt-sea 1
cargo run --manifest-path ../NextReader/engine/source_cli/Cargo.toml -- chapter repo/wasm/org.nextreader.testsource.wasm https://testsource.nextreader.dev https://testsource.nextreader.dev/chapter/lanterns-of-the-salt-sea/1
```
