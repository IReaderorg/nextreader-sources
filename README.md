# NextReader Sources

External Rust WebAssembly (`.wasm`) sources and optional JSON plugins for **NextReader**.

Every source in this repository compiles once to `wasm32-unknown-unknown` (ABI v1) and runs identically on **Android, iOS, Windows, macOS, and Linux** inside NextReader's pure-Rust `wasmi` sandbox.

## Add This Repository in NextReader

In NextReader, open **Sources → Add source** (or **Sources → Repositories**) and enter:

```text
https://raw.githubusercontent.com/IReaderorg/nextreader-sources/repo/index.min.json
```

NextReader downloads `index.min.json`, verifies ABI v1 and exact SHA-256 digests, and prompts you to approve each source's website origins before installing.

## Optional plugins

On a NextReader version that supports plugins, open **More → Plugins → Browse repository**
and use the same `index.min.json` URL as above. Pick a theme, reading timer,
speech preset or translation provider to install. **More → Plugins → Install from file** also
accepts one plugin JSON file. Adding a source never installs a plugin.

[Plugin data](plugins/) includes 12 light/dark theme pairs, 13 Gradio speech presets,
5 translation presets, and a Pomodoro reading timer adapted from [IReader Plugins](plugins/NOTICE.md).
They configure existing reader capabilities. Installing one does not authorize
a provider request. Keep credentials in the reader. A remote provider may require
an account or a working server. New protocols and native features need reader support.

To update a plugin, edit its `plugins/<id>.json` file, keep its ID and kind stable,
and increase the integer `version`. Run `python tools/build_repo.py` and
`python -B -m unittest discover -s tools -p test_build_repo.py`. The builder
writes compact UTF-8 files of up to 32 KiB each and puts their URLs, sizes and
SHA-256 digests in the optional `plugins` array of both indexes. It supports
up to 128 ABI 1 packages. Readers that only support sources ignore that array.

## Public SDK and ABI 1

Depend on `nextreader_source_sdk` alone. Implement `Source` and call
`export_source!(YourType)`. The SDK exposes manifest, listings, filters,
browsing, search, details, chapter pages and ordered text, HTML or image
content. A custom implementation can call `host::{http, html, settings,
webview}` and the individual `simple` helpers without a template. Return a
short error without page text, links or credentials. The host enforces
the installation's grants, redirects, memory, fuel, timeout and
cancellation. A request can fail at any host call. Stop the operation
on failure and keep keys stable across retries and upgrades.

For optional media or reader-supplied pages, also implement
`ExtendedSource` and use `export_extended_source!` **instead of**
`export_source!`. The exports, imports and ABI version stay the same.
A v1 manifest carries optional top-level `extensions.media` and
`extensions.page` declarations. Leave an operation undeclared to opt
out. Older hosts ignore optional fields. Offer useful v1 behavior for
those hosts. A required extension needs a compatible host before use.

- `media_advertisement` declares ordered kinds and capabilities. Version 1
  supports novel text, manga and manhua images, and movie and serial
  video descriptors. `media` returns ordered items and parts with stable
  keys. Use temporary links only as data. The host checks expiry and
  origins. A descriptor does not imply a player is available.
- `page_actions` opts into `BookDetails` or `Chapters`. Parse the supplied
  response through the same parser as the ordinary operation. The host
  sends only the reader-approved URL and document, without cookies,
  headers or network access. Reject incomplete or unrelated documents.
  Never report a partial page as the entire chapter list.

Check the SDK independently with `cargo test --locked -p nextreader_source_sdk`
and `cargo check --locked -p nextreader_source_sdk --target wasm32-unknown-unknown`.
Neither command builds the template or a packaged source.

## Optional factory

For shared defaults, depend on `nextreader_template_simple_html` and
implement `factory::Site`. Return a `Definition` from `definition()`, then
export `Factory<YourType>` through the same SDK macro. Start with
`Definition::custom(manifest)`. Configure only the listings, routes,
selectors and ordering you use. Call `validate()` in the source's native
tests. The built-in selectors cover tag names, IDs, classes, descendant
and child combinations and comma groups.

Override an entire operation (`list`, `search`, `details`, `chapters` or
`content`) or only the part that differs. To reuse the normal request but
change the result, override `parse_details` and call
`def.parse_details(self, key, response)?` before editing the fields.
Calling the same hook on `self` would recurse. Request construction,
headers, authorization, transport, settings, pagination, images, chapter
order, error mapping and extension hooks are independently selectable.
The host applies the same permissions and resource limits to every path.
Use the public SDK alone for full control.

`python tools/build_repo.py --gzip` additionally creates smaller
`.wasm.gz` files when beneficial. Only serve them on the original URL
with negotiated gzip encoding, `Vary: Accept-Encoding` and a raw fallback.
Each digest covers the decoded module. Keep optional static PNG icons
outside the module, at most 128 KiB and 256 pixels per side. The index
records their digest and size. Choose a fresh output directory or an
intact previously generated repository.

## Repository Layout

```text
plugins/                   # Optional themes, timer, speech and translation data (plugin ABI 1)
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
  build-and-publish.yml    # Verifies PRs & pushes, and publishes repo/ to the `repo` branch on main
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
- `repo/plugins/<id>.json`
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
