# Source author guide

Start with the ABI 1 interface in [the public SDK](sdk/src/lib.rs). This repository is the only checkout a source author needs. The app supplies the sandbox and heavy libraries. The source ships one small WASM module and, optionally, a separate PNG icon.

## What you can depend on

| Surface | Author guidance |
| --- | --- |
| Established ABI 1 | Use `Source`, `protocol`, `export_source!`, the original host HTTP/HTML/settings calls and stable IDs. The two existing sources used this contract before the current changes. |
| Established optional factory | [Test Source](sources/en/testsource/src/lib.rs) replaces most default operations. [FreeWebNovel](sources/en/freewebnovel/src/lib.rs) mixes custom responses and the HTML factory. Both styles use the same ABI. |
| Provisional additions | The new author CLI protocol, templates, typed extensions, HTTP v2, variants and signed repository metadata are local development work. Their acceptance tests and cross-version checks are outstanding. Keep new work on the established surface where possible. |
| Distribution | No verified standalone CLI artifact or digest is pinned yet. Do not fetch a random binary or derive the expected digest from an untrusted download. The exact current SDK edits are also local until released. |

The SDK crate's `0.1.0`, the tool's `0.1.0`, the module's integer release version, CLI protocol 1 and WASM ABI 1 are independent. Treat a reviewed immutable SDK revision and its Cargo.lock as a pair. A crate version alone does not identify a draft.

## Start with the existing checkout

Open a terminal at the root of `nextreader-sources`. Use Rustup with the [pinned toolchain](rust-toolchain.toml). The first two commands install the toolchain and WASM target. Fetch locked dependencies once when online. The optional helper scripts use Python 3.11 or newer.

```sh
rustup toolchain install 1.98.1 --profile minimal
rustup target add wasm32-unknown-unknown --toolchain 1.98.1
cargo fetch --locked --target wasm32-unknown-unknown
```

You can edit the SDK-based code without a CLI. The [direct template](tools/templates/direct.rs.in) uses the SDK alone. The [HTML template](tools/templates/simple_html.rs.in) adds the optional factory. These are unregistered templates. No package is activated by opening them.

When builds resume, the independent SDK and both existing modules can be built with Cargo alone.

```sh
cargo build --offline --locked --target wasm32-unknown-unknown -p nextreader_source_sdk
cargo build --offline --locked --target wasm32-unknown-unknown --release -p source_en_testsource -p source_en_freewebnovel
```

## Choose a stable authoring path

1. Keep the source ID, language, integer version, adult flag and origins in `source.toml` aligned with `SourceManifest`. Preserve existing source IDs verbatim. Keep only the approved website origins in `base_urls`. Declare separate cover origins when necessary.
2. Keep work and chapter keys stable across pagination, searches, retries, sorting and domain moves. Use the same keys in details, the chapter list and content. Never use a display title, index, temporary URL, bearer value or redirect as an identifier. For existing v1 sources, retain the established URL key format.
3. For direct implementations use `Source` and `export_source!(SiteConfig)`. The SDK exposes listings, filters, browse, search, details, chapter pages, content and the individual host helpers. No template must be imported.
4. For the HTML factory, provide `factory::Site::definition`, use `Factory<SiteConfig>` in the export and customize only the routes, selectors or hooks that differ. Every default can be replaced. Metadata-only configuration starts at `Definition::custom(manifest)`. A paged listing needs both `{page}` and a next selector. A search route needs a `{query}` parameter. Choose `Media::Prose`, `Images` or `Mixed` to preserve document order.
5. Increase the release version for changed bytes. Keep the previous module, index, permission list and cases. A change to keys, request semantics, grants or persisted settings requires an explicit migration plan.

To post-process an existing parser, delegate to the definition inside your `Site` implementation. Calling the hook on `self` here would recurse.

```rust
fn parse_details(
    &self,
    def: &Definition<'_>,
    key: &str,
    response: &HostHttpResponse,
) -> Result<BookDetails, String> {
    let mut details = def.parse_details(self, key, response)?;
    details.title = details.title.trim().to_owned();
    Ok(details)
}
```

Request construction, headers, authorization, transport, parsing, pagination, sorting and error mapping each have their own hooks in [Site](templates/simple_html/src/factory/source.rs). Replace `details` to own the full operation. A source may move between the two paths without changing its ID or keys.

## Use a compatible standalone CLI when available

The native executable is named `nextreader-source`, distinct from the reader's `nextreader source` command. Use the standalone executable on PATH. It needs no Flutter, app checkout, native host build or submodule. Use only a binary authenticated through a trusted distribution channel for your operating system and CPU.

The optional Python selector verifies the executable digest before launching it. [tools/cli.toml](tools/cli.toml) pins the expected version, protocol, ABI and reviewed per-platform digests. Until release, a maintainer can supply an **independently trusted** local binary and expected SHA-256 for development. In PowerShell, set both variables in the same terminal. Replace the placeholders with the actual absolute path and trusted 64-character lowercase hex digest.

```powershell
$env:NEXTREADER_SOURCE_CLI = '<absolute path to nextreader-source.exe>'
$env:NEXTREADER_SOURCE_CLI_SHA256 = '<trusted sha256>'
python tools/source.py version
python tools/source.py list
```

On macOS or Linux use `export NEXTREADER_SOURCE_CLI=...` and `export NEXTREADER_SOURCE_CLI_SHA256=...`. The helper rejects an unpinned binary in CI and refuses an incompatible handshake. Verify the raw executable before first use if you skip the Python helper. Do not store absolute paths in the repository.

When verification resumes, run one of these workflows. The helper accepts a unique folder name, a language/slug pair, a Cargo package or a source ID. Use the exact ID for a bundled variant.

```sh
python tools/source.py inspect testsource
python tools/source.py test testsource
python tools/source.py run freewebnovel --case details --trace
python tools/source.py watch freewebnovel --case search-rtl
python tools/source.py docs testsource
```

The helper builds the selected crate first. It uses `cases.json` in the selected source directory or [the existing cases](tools/cases/) for these two packages. Watch rebuilds and replays after edits. Interrupt with Ctrl+C. Build failures must be fixed before interpreting results.

The same standalone executable works without Python. Run the following from the source checkout with the default Cargo target directory. Substitute `CARGO_TARGET_DIR` if you have configured a different one.

```sh
nextreader-source --version --json
nextreader-source build source_en_testsource
nextreader-source inspect target/wasm32-unknown-unknown/release/source_en_testsource.wasm
nextreader-source test target/wasm32-unknown-unknown/release/source_en_testsource.wasm --cases tools/cases/testsource.json
nextreader-source build source_en_freewebnovel --cases tools/cases/freewebnovel.json --case details --trace
```

For a resolver case use `{"op":"resolve","version":1,"work_key":"example"}` with the same optional fields as `content`. Expect `{"kind":"content"}`. Only that case’s synthetic response origins and optional `grants` array of canonical HTTPS origins are eligible. Every origin must appear in the selected manifest. Grants can describe a returned asset without contacting it. Each actual request still needs an exact ordered fixture response.

## Create and iterate later

The current project keeps only Test Source and FreeWebNovel. For future authorized work, the scaffold syntax is `nextreader-source new LANG SLUG NAME ORIGIN --template direct` or `--template simple_html`. The legacy Python entry point `python tools/new_source.py` accepts the same arguments. No existing directory is replaced. A newly added local workspace member needs one intentional lock update. Use `cargo metadata --offline --format-version 1` and review only the expected local package changes before returning to locked builds. Never refresh dependencies as part of routine source edits.

The routes and selectors in a new scaffold are generic. Customize them for your authorized content. Keep a short synthetic page outside user data and run `nextreader-source selector PAGE.html` to try CSS interactively. Enter `:quit` to leave. Pass a selector and `--attr href` for one attribute query. Do not save raw production HTML, secrets, cookies or user records.

Offline replay uses a UTF-8 JSON object with `version: 1`, the exact `source` ID and up to 64 named cases. Each case supplies an ABI request, ordered synthetic responses and a nested expected result or a stable `expectError` code. A case must consume its own responses. Names select one workflow with `--case`. Arrays in expectations match an ordered prefix, and an empty expected array means an empty result. Add sentinel records or separate page assertions where length matters. `--trace` is for redacted request information. With no case file only manifest, listings and filters are exercised. Passing a URL in a fixture never grants network access.

## Optional extensions and older readers

Use `ExtendedSource` and `export_extended_source!` for negotiated operations. Keep the original `Source` methods usable on older readers if the extensions are optional. A plain export still supports legacy actions only. The optional factory implements the same trait, so no adapter package is needed.

| Contract | Version | Declaration and limits |
| --- | --- | --- |
| Legacy host HTTP, HTML, settings and filters | 1 | Existing ABI 1 operations. Legacy media and supplied-page actions retain their own advertisements and callbacks. |
| `host.http` | 2 | Declare `HTTP_V2`. Use [Request](sdk/src/host/request.rs). A v2 source must use the scoped envelope. The factory can override `scoped_request`. Cookies and bearer are off by default. |
| `host.http.write`, `host.http.cookies`, `host.http.bearer` | 1 | Each needs HTTP v2 and independent permission. Credentials stay in the host. A rejected request must never retry with greater authority. |
| `source.accounts` | 1 | Optional public device-code clients from [accounts](sdk/src/accounts.rs). Declare `HTTP_V2` and `BEARER` too. `accounts()` stays offline. A website must support public clients and [device authorization](https://www.rfc-editor.org/rfc/rfc8628.html) on the same approved HTTPS origin. Ask for the minimum scopes, use no client secret and provide a signed-out path. Only the reader can initiate sign-in, finish, renew and disconnect. Credentials never enter the guest. |
| `host.http.sse` | 1 | Requires HTTP v2 and a separate foreground grant. Use `host::request::Events::new(url).read()` for one anonymous HTTPS window, up to 16 events, 64 KiB and five seconds. No automatic reconnect. WebSocket support is unavailable. |
| `host.utilities` | 1 | Pure, bounded [host helpers](sdk/src/host/utilities.rs). Check support or provide a legacy parser. |
| `source.content` | 1 | Use [content](sdk/src/content.rs) or factory `work_page`. Work, part and asset keys remain separate from temporary fetch URLs. Use `..Default::default()` for additive models. |
| `source.metadata`, `source.extractor`, `source.broadcast` | 1 | Require content v1. Extractors have independent grants. A programme must require both content and broadcast, with explicit live, replay and seek rights. |
| `source.resolve` | 1 | Declare `CONTENT` and `RESOLVE`. Keep `content` or factory `work_page` offline. Override `resolve` only for an explicitly selected asset or installed extractor. Use the same keys, kinds, edition and language when returning a fresh URL. The reader uses an anonymous context for each lookup, with up to four requests, two MiB per response and a 12-second deadline. |
| `source.storyboard` | 1 | Requires content v1. Use [Storyboard](sdk/src/storyboard.rs) for optional same-origin preview sheets. Give each a stable segment-local ID, independent preview permission and an expiry where applicable. Unsupported readers omit previews. |
| `source.updates` | 1 | Optional chapter deltas. A missing cursor seeds a watermark before a full refresh. Later pages may upsert stable chapter keys. Omission never deletes a chapter. A stale or unsupported cursor falls back to the full catalog. |
| `source.preferences` | 1 | Offline [schema](sdk/src/preferences.rs) or `preference_schema`. Increment the schema version on changes, give renamed fields aliases, and never put secrets in saved preferences. |
| `source.discovery` | 1 | [Schema and typed actions](sdk/src/discovery.rs) or factory `discover`. Schema requests are offline. Use explicit actions, stable item keys and reliable mappings. |
| Multiple source identities | 1 | `templates::Variants` plus `export_source!(Package, dispatch_variants)`. Each `[[variants]]` metadata row has a distinct ID. Older readers cannot select an identity and must not install a default variant. |

For a deferred item, keep the work, part, segment and track keys stable. The ordinary asset request identifies the part and track. An extractor receives only a private opaque work key and its own cursor. A resolver returns the same `content::Page` shape as the offline operation. Never use a temporary URL as a key. An older host can still read direct eligible entries. If a capability is essential for correctness, require it along with its prerequisites.

The CLI version report lists `hostContracts`, the ID and version pairs understood by its embedded host. An older protocol 1 report may lack this field. Use the reviewed CLI release and its digest, never infer feature support from the ABI or assume the CLI can run every app operation.

Use [named feature constants](sdk/src/capabilities.rs) such as `CONTENT.optional()` and `PREFERENCES.required()` in `capabilities()`. The guest may probe `Feature::supported()` without requesting an origin. Feature support never grants access. Unsupported optional contracts are skipped. Unknown required versions stop activation. Updated extended exports with required declarations refuse hosts that lack negotiation. Earlier guests without that guard still need an explicit compatible host before distribution. Keep the last working package for rollback. There is no verified minimum app release for these drafts.

Use the SDK [template helpers](sdk/src/templates.rs) independently for HTML, REST, GraphQL, RSS, Atom, OPDS, manga, audio or video. They can be used without the HTML factory. Keep selectors and site rules in the source. Never automate a challenge or impersonate another client. Parse reader-approved page data through the ordinary parser without opening a second network request.

## Package and migrate

Compare a saved module with a proposed local build before replacing any installed source.

```sh
python tools/source.py compare testsource PREVIOUS.wasm
nextreader-source compare PREVIOUS.wasm PROPOSED.wasm
nextreader-source compare PREVIOUS.wasm PROPOSED.wasm --source ID --previous-source OLD_ID
```

Keep the previous module outside the build output. The helper builds only the proposed package. The direct command reads two compiled files and matches bundle variants by ID. Use `--source ID` for one selection and `--previous-source OLD_ID` only for an intentional identity comparison. A changed ID still needs explicit migration. The offline JSON describes host acceptance, skipped optional features, origin and size changes, setting keys, missing aliases and rollback risks. A zero exit means both contracts were accepted by this host. It cannot certify saved data, release signatures, granted access or behavior on older hosts.

`nextreader-source package MODULE.wasm --out FILE` and `nextreader-source validate MODULE.wasm` operate on a local artifact. Use `python tools/build_repo.py --out-dir FOLDER --gzip` for an entire local repository. Validate the final optimized module against the generated index with `nextreader-source validate MODULE.wasm --index INDEX.json --repo-url HTTPS_URL`. For a signed index add `--public-key KEY --signature FILE` and supply the trusted public key and detached signature separately. A local signature check has no installed profile's replay history. Repeat by ID for every variant. Compare decoded bytes, metadata, size, permissions and stable results. Repository signing and release are separate, explicit operations.

To prepare a signed index **without signing or publishing**, pass `--release-plan PLAN.toml` to the Python builder. The plan may set a strictly increasing positive `sequence` and future UTC Unix `expires_at` together. The canonical primary is `BASE_URL/index.json`. A `[head."SOURCE_ID"]` table can add `changelog`, `maintenance`, `dependencies`, `replacements` and up to six same-origin screenshot records with `url`, `sha256` and `size`. Under `[[archive]]`, provide an existing `id`, a local package `folder` relative to the plan, and a `channel` of `stable`, `beta` or `development`. Retain the immutable historical URLs separately. The builder reads metadata and leaves historical files in their original locations.

The signed contract uses a detached Ed25519 signature over the exact served primary bytes at `index.json.sig` as 128 lowercase hex characters. Mirrors serve those same bytes. Distribute the trusted public key separately. Reformatting the index changes the signed bytes. Never put signing keys in this repository. Leave the existing unsigned v1 path in place for readers without a trust policy.

A compatible update adds optional fields or features. If the meaning of an operation changes, keep the old decoder and introduce a new version. Do not reuse an old key for a new work, chapter, translation, edition or asset. Preserve old setting aliases and support both directions of rollback until every supported reader can migrate. Retire a version only after documenting the replacement, minimum compatible reader, fallback behavior, deprecation window and evidence on old and new guests.

Release acceptance remains open. It includes a clean single-checkout run on each supported tool platform, the independent SDK build, original and current versions of both guests on controlled responses, old and new hosts, malformed contracts, upgrade, offline reopen, rollback with saved data, packaged size and the applicable app and device gates.
