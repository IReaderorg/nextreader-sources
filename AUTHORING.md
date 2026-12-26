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

When builds resume, the independent SDK and both existing modules can be built with Cargo alone. The optional shortcut `python tools/source.py build testsource --wasm-only` selects one existing package and runs the same locked offline Cargo build with path remapping. It does not invoke a host, check behavior or publish anything.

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

The optional Python selector verifies the executable digest before each launch. It looks first at an explicit `NEXTREADER_SOURCE_CLI` path, then at `tools/bin/<platform>/nextreader-source` in this checkout, then on PATH. On 64-bit Windows the portable location is `tools/bin/windows-x86_64/nextreader-source.exe`. The portable directory is ignored by Git. [tools/cli.toml](tools/cli.toml) pins the expected version, protocol, ABI and reviewed per-platform digests. Until release, a maintainer can supply an **independently trusted** local binary and expected SHA-256 for development. In PowerShell, set both variables in the same terminal. Replace the placeholders with the actual absolute path and trusted 64-character lowercase hex digest.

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

The helper builds the selected crate first unless you pass `--artifact FILE` to `inspect`, `docs`, `run`, `test`, `compare`, `validate` or `package`. Use the unpacked file from `repo/wasm/` to exercise the exact optimized bytes referenced by an index. The selected ID and CLI checks still apply. For example, run `python tools/source.py test testsource --artifact <packaged-module.wasm>` with the actual path. It uses `cases.json` in the selected source directory or [the existing cases](tools/cases/) for these two packages. Watch rebuilds and replays after edits. Interrupt with Ctrl+C. Build failures must be fixed before interpreting results.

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

For repeated edits use `nextreader-source build PACKAGE --watch --cases tools/cases/NAME.json`. Keep the case file in the checkout. The command watches the selected package, its local dependencies and the selected case file. Rebuild explicitly after changing a custom build script’s external inputs.

### Reader operations

These optional cases use the app’s Rust operations without a reader profile. They leave the source ABI unchanged. Use the same synthetic `responses` and `expect` or `expectError` fields as an ABI case.

| Request | What to expect |
| --- | --- |
| `{"op":"reader_catalog","version":1,"book_key":"…"}` | `kind: reader_catalog`, `info`, `publicationStatus`, `pageCount`, `chapterCount` and deduplicated `chapters` in reading order. Chapter rows contain `url`, `title` and optional positive `uploadedAtMs`. The catalog must reach its final page within 100 pages and the case’s 32-response budget. |
| `{"op":"reader_filters","version":1,"selected":[{"id":"genre","value":"Fantasy"}]}` | `kind: reader_filters`, reader-visible `filters` and validated `selected` values in guest order. Omit `selected` to inspect available filters. |
| `{"op":"reader_chapter","version":1,"chapter_key":"…"}` | `kind: reader_chapter`, reader `text` and `images` with zero-based part `sequence`, UTF-8 byte `textOffset` and optional `alt`. No images are fetched. |

### Synthetic permissions and request matching

To replay a user-approved WebView result, use a separate ordered `"webview":[{"url":"https://approved.example/work/1","html":"<main>Example</main>","waitSelector":"main"}]` array with a synthetic page on the selected source’s declared base origin. Use a canonical public HTTPS URL with no query, fragment or credentials. An optional selector asserts an exact match. Each HTML body is limited to 1 MiB. HTTP and WebView responses share a 32-entry limit and a 4 MiB case file. Omit the field for verification-required behavior. An empty array forbids uncached WebView fetches. Unused or mismatched entries fail the case. This runs offline with no browser, live session or cookies.

Optional case fields exercise the same negotiated host contracts without a live client. Each case and module gets fresh state. Do not copy website responses, cookies, credentials or user data into cases.

- `access` is a list of objects with a declared HTTPS `origin` and optional `writes` (an array of allowed methods), `events`, `sockets`, `cookies`, `bearer` and `refresh` flags. All flags default to false. Refresh needs bearer. The host generates temporary synthetic values. The anonymous `resolve` operation rejects these overrides.
- `preferences` applies an ordered array of `{"key":"quality","values":["auto"]}` edits through the guest’s declared schema. Supply visible editable keys only. Use `{"op":"accounts","version":1}` to exercise public device account metadata offline.
- An HTTP reply can supply a UTF-8 `body` or a `bytes` array. Use lower-case `headers` for range, caching, rate limits or redirects. `setSession: true` creates a synthetic cookie. `expectRequest` can match an exact synthetic `body`, a subset of safe `headers`, a boolean `cookie` presence and `credential` set to `none`, `original` or `replacement`. Raw authorization and cookie headers are rejected.
- Use `contentType` set to `text/event-stream` for SSE. A WebSocket reply takes the form `{"url":"wss://example.org/events","messages":["ready"]}` on the corresponding approved origin. Messages are synthetic text only. An unmatched request fails the case and never falls back to the internet.

## Optional extensions and older readers

Use `ExtendedSource` and `export_extended_source!` for negotiated operations. Keep the original `Source` methods usable on older readers if the extensions are optional. A plain export still supports legacy actions only. The optional factory implements the same trait, so no adapter package is needed.

| Contract | Version | Declaration and limits |
| --- | --- | --- |
| Legacy host HTTP, HTML, settings and filters | 1 | Existing ABI 1 operations. Legacy media and supplied-page actions retain their own advertisements and callbacks. |
| `host.http` | 2 | Declare `HTTP_V2`. Use [Request](sdk/src/host/request.rs). A v2 source must use the scoped envelope. The factory can override `scoped_request`. Cookies and bearer are off by default. |
| `host.http.write`, `host.http.cookies`, `host.http.bearer` | 1 | Each needs HTTP v2 and independent permission. Credentials stay in the host. A rejected request must never retry with greater authority. |
| `source.accounts` | 1 | Optional public device-code clients from [accounts](sdk/src/accounts.rs). Declare `HTTP_V2` and `BEARER` too. `accounts()` stays offline. A website must support public clients and [device authorization](https://www.rfc-editor.org/rfc/rfc8628.html) on the same approved HTTPS origin. Ask for the minimum scopes, use no client secret and provide a signed-out path. Only the reader can initiate sign-in, finish, renew and disconnect. Credentials never enter the guest. |
| `host.http.sse` | 1 | Requires HTTP v2 and a separate foreground grant. Use `host::request::Events::new(url).read()` for one anonymous HTTPS window, up to 16 events, 64 KiB and five seconds. No automatic reconnect. |
| `host.http.websocket` | 1 | Provisional. Requires HTTP v2 and separate reader approval for the matching HTTPS origin. Use `host::request::WebSocket::new(url).read()` for a single anonymous `wss://` window of up to five seconds, 16 text messages, 16 KiB each and 64 KiB total. No query, credentials, fragments, redirects, outgoing guest messages or background reads. |
| `host.utilities` | 1 | Pure, bounded [host helpers](sdk/src/host/utilities.rs). Check support or provide a legacy parser. |
| `source.content` | 1 | Use [content](sdk/src/content.rs) or factory `work_page`. Work, part and asset keys remain separate from temporary fetch URLs. Use `..Default::default()` for additive models. |
| `source.metadata`, `source.extractor`, `source.broadcast` | 1 | Require content v1. Extractors have independent grants. A programme must require both content and broadcast, with explicit live, replay and seek rights. |
| `source.illustrated` | 1 | Declare `CONTENT`, `RESOLVE` and `ILLUSTRATED`. For an online chapter index return `Work::illustrated_catalog(key, kind, title).into()` from offline `content`. After consent, `resolve` without a part returns chapter headers with empty segments. With a part key, return only that chapter’s ordered image and text segments. Keep work and chapter keys, kinds and chapter titles stable. Images have their own approval. For static catalogs use ordinary `content` without this feature. |
| `source.extractor_only` | 1 | Require `CONTENT`, `EXTRACTOR` and `EXTRACTOR_ONLY` together for a dedicated service. It stays in source management and has no catalog. A source that also offers books omits only the last marker. |
| `source.resolve` | 1 | Declare `CONTENT` and `RESOLVE`. Keep `content` or factory `work_page` offline. Override `resolve` only for an explicitly selected asset, installed extractor or approved illustrated lookup. Use the same keys, kinds, edition and language when returning a fresh URL. The reader uses an anonymous context for each lookup, with up to four requests, two MiB per response and a 12-second deadline. |
| `source.storyboard` | 1 | Requires content v1. Use [Storyboard](sdk/src/storyboard.rs) for optional same-origin preview sheets. Give each a stable segment-local ID, independent preview permission and an expiry where applicable. Unsupported readers omit previews. |
| `source.updates` | 1 | Optional chapter deltas. A missing cursor seeds a watermark before a full refresh. Later pages may upsert stable chapter keys. Omission never deletes a chapter. A stale or unsupported cursor falls back to the full catalog. |
| `source.preferences` | 1 | Offline [schema](sdk/src/preferences.rs) or `preference_schema`. Increment the schema version on changes, give renamed fields aliases, and never put secrets in saved preferences. |
| `source.discovery` | 1 | [Schema and typed actions](sdk/src/discovery.rs) or factory `discover`. Schema requests are offline. Use explicit actions, stable item keys and reliable mappings. |
| Multiple source identities | 1 | `templates::Variants` plus `export_source!(Package, dispatch_variants)`. Each `[[variants]]` metadata row has a distinct ID. Older readers cannot select an identity and must not install a default variant. |

For a dedicated extractor, provide `manifest()` with `supports_latest: false` and call `nextreader_source_sdk::extractor_catalog!();` inside `impl Source`. In `impl ExtendedSource`, start `capabilities()` with `templates::extractor::required()` and implement `content`. For approved network resolution add `RESOLVE` and implement `resolve`. Export with `export_extended_source!`. Both helpers are optional. Omit listing, filter, legacy media, supplied-page, metadata-provider, illustrated-catalog, discovery and update declarations. Older readers without the required role must reject activation. Never change an existing catalog's identity into a dedicated service.

For a deferred item, keep the work, part, segment and track keys stable. The ordinary asset request identifies the part and track. An extractor receives only a private opaque work key and its own cursor. A resolver returns the same `content::Page` shape as the offline operation. Never use a temporary URL as a key. An older host can still read direct eligible entries. If a capability is essential for correctness, require it along with its prerequisites.

The CLI version report lists `hostContracts`, the ID and version pairs understood by its embedded host. An older protocol 1 report may lack this field. Use the reviewed CLI release and its digest, never infer feature support from the ABI or assume the CLI can run every app operation.

The edition editor reads optional hints from the first offline `content` response for an unambiguous work URL. Supply `Work.title`, `titles`, `kind`, `language` and `external_ids` using `isbn`, `anilist`, `mal`, `tmdb` or `imdb`. Include the `tt` prefix for IMDb. A same-origin public `share_url` can suggest an alias when its path is also a declared stable work key. Never send tracking parameters or temporary links. The reader chooses each suggestion before saving.

For a range-capable endpoint use `host::request::Request::get(url).read_chunks(limit, consume)` under HTTP v2. Each callback receives a bounded byte slice. Keep the sink provisional until the call succeeds. The cap is 32 chunks of up to 256 KiB and no more than 8 MiB total. Smaller operation budgets still apply. Multi-chunk responses need a stable strong ETag. Redirects are off and the next request sends `If-Match`. For playback or full books, return descriptors and let the reader stream or import them.

For offline copies, use a stable segment and track key. A `document` track with `format` set to `epub`, `pdf` or `cbz` can offer an import up to 32 MiB. Set `download` only when the reader has permission to keep a local copy. The user must approve the download and any required origin access separately. An illustrated chapter can include ordered text and image segments. The current save path accepts up to 128 images, 16 deferred resolutions, 2 MiB of text and 48 MiB each of transferred and stored image data. Every selected image must permit downloads, including the resolved version. The reader rejects an incomplete copy.

Use [named feature constants](sdk/src/capabilities.rs) such as `CONTENT.optional()` and `PREFERENCES.required()` in `capabilities()`. The guest may probe `Feature::supported()` without requesting an origin. Feature support never grants access. Unsupported optional contracts are skipped. Unknown required versions stop activation. Updated extended exports with required declarations refuse hosts that lack negotiation. Earlier guests without that guard still need an explicit compatible host before distribution. Keep the last working package for rollback. There is no verified minimum app release for these drafts.

Use the SDK [template helpers](sdk/src/templates.rs) independently for HTML, REST, GraphQL, RSS, Atom, OPDS, manga, audio or video. They can be used without the HTML factory. Keep selectors and site rules in the source. Never automate a challenge or impersonate another client. Parse reader-approved page data through the ordinary parser without opening a second network request.

## Package and migrate

For a planned upgrade, save the **previous trusted CLI's** `--version --json` output as UTF-8 before changing tools. With the new CLI, use the saved report on the proposed module.

```sh
nextreader-source inspect PROPOSED.wasm --target-host previous-host.json
nextreader-source inspect PROPOSED.wasm --target-host legacy
python tools/source.py inspect testsource --target-host legacy
```

The top-level result describes the local tool. `target` is a declaration comparison only. An ABI mismatch, unsupported required capability or missing variant selection returns a nonzero exit. `needsFallback` lists optional features to handle on that target. `legacy` models a single ABI 1 guest on an older reader without negotiation. An older version report without `hostContracts` cannot describe feature support. Run the actual older app and saved-library upgrade scenarios before distribution.

Compare a saved module with a proposed local build before replacing any installed source.

```sh
python tools/source.py compare testsource PREVIOUS.wasm
python tools/source.py compare testsource PREVIOUS.wasm --cases tools/cases/testsource.json
nextreader-source compare PREVIOUS.wasm PROPOSED.wasm
nextreader-source compare PREVIOUS.wasm PROPOSED.wasm --source ID --previous-source OLD_ID
```

Keep the previous module outside the build output. The helper builds only the proposed package. The direct command reads two compiled files and matches bundle variants by ID. Use `--source ID` for one selection and `--previous-source OLD_ID` only for an intentional identity comparison. A changed ID still needs explicit migration. The offline JSON describes host acceptance, skipped optional features, origin and size changes, setting keys, missing aliases and rollback risks. With `--cases FILE`, both modules receive identical synthetic responses. Use the proposed source ID in the fixture. Add `--case NAME` to isolate one workflow. The `replay` summary reports counts and categories of changes without printing response bodies. Changed behavior or unmet expectations cause a nonzero exit. The module release number alone does not count as a behavior change. Without cases, a zero exit means both contracts were accepted by this host. Neither mode certifies saved data, release signatures, granted access or behavior on older hosts.

`nextreader-source package MODULE.wasm --out FILE` and `nextreader-source validate MODULE.wasm` operate on a local artifact. Use `python tools/build_repo.py --out-dir FOLDER --gzip` for an entire local repository. Validate the final optimized module against the generated index with `nextreader-source validate MODULE.wasm --index INDEX.json --repo-url HTTPS_URL`. For a signed index add `--public-key KEY --signature FILE` and supply the trusted public key and detached signature separately. A local signature check has no installed profile's replay history. Repeat by ID for every variant. Compare decoded bytes, metadata, size, permissions and stable results. Repository signing and release are separate, explicit operations.

**Package requirements (provisional).** Omit `source.dependencies` for standalone guests. A guest that depends on another package declares this capability as required v1. Its offline `{"op":"dependencies","version":1}` operation returns `{"kind":"dependencies","version":1,"requirements":[...]}`. Older hosts without this capability must reject it.

Copy the ordered `requirements` array into `source.toml` using `[[requirements]]` for the main source and `[[variants.requirements]]` for the relevant variant. Each of the 1 to 16 rows needs an `id` and a positive `min_version`. The optional inclusive `max_version` must be at least the minimum. Versions are unsigned 32-bit integers. An optional `sha256` pins the exact module with 64 lowercase hex characters. IDs must be unique ignoring case and cannot refer to the declaring source.

The builder includes matching `dependencies` IDs in order. A release plan can supply the same array in head or archive metadata. Existing name-only lists remain valid for legacy packages. `inspect`, `docs` and `compare` show the guest declarations. With `--index FILE --repo-url HTTPS_URL`, `validate` and `package` require an exact match for each selected variant before accepting or writing the module. These offline checks neither establish availability nor install dependencies or grant permissions.

To prepare a signed index **without signing or publishing**, pass `--release-plan PLAN.toml` to the Python builder. The plan may set a strictly increasing positive `sequence` and future UTC Unix `expires_at` together. The canonical primary is `BASE_URL/index.json`. A `[head."SOURCE_ID"]` table can add `changelog`, `maintenance`, `dependencies`, `requirements`, `replacements` and up to six same-origin screenshot records with `url`, `sha256` and `size`. Under `[[archive]]`, provide an existing `id`, a local package `folder` relative to the plan, and a `channel` of `stable`, `beta` or `development`. Retain the immutable historical URLs separately. The builder reads metadata and leaves historical files in their original locations.

The signed contract uses a detached Ed25519 signature over the exact served primary bytes at `index.json.sig` as 128 lowercase hex characters. Mirrors serve those same bytes. Distribute the trusted public key separately. Reformatting the index changes the signed bytes. Never put signing keys in this repository. Leave the existing unsigned v1 path in place for readers without a trust policy.

A compatible update adds optional fields or features. If the meaning of an operation changes, keep the old decoder and introduce a new version. Do not reuse an old key for a new work, chapter, translation, edition or asset. Preserve old setting aliases and support both directions of rollback until every supported reader can migrate. Retire a version only after documenting the replacement, minimum compatible reader, fallback behavior, deprecation window and evidence on old and new guests.

Release acceptance remains open. It includes a clean single-checkout run on each supported tool platform, the independent SDK build, original and current versions of both guests on controlled responses, old and new hosts, malformed contracts, upgrade, offline reopen, rollback with saved data, packaged size and the applicable app and device gates.
