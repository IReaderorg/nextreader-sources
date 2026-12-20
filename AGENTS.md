# NextReader Sources

Read [README.md](README.md) and check Git status before editing. Preserve unrelated work. Do not add sources, publish packages, push commits or change release automation without explicit user authorization.

## Source development contract

- Source authors must be able to build and test from a single clone of `nextreader-sources` with the Rust toolchain, the WASM target and a compatible prebuilt CLI. Never require an app checkout, Flutter, a sibling path, a Git submodule or building the native host locally.
- `nextreader-sources/sdk` owns the public guest SDK. IReaderNext owns the production runtime, sandbox, installer, validation rules and the `nextreader-source` executable. Do not copy, fork or periodically sync these implementations. The existing app SDK mirror is transitional. Before changing either SDK, coordinate migration of app consumers to a pinned SDK release or immutable revision. Check the existing copies for drift and preserve locked builds.
- The standalone CLI distribution is a target until a verified release exists. Use the same Rust operations and limits as the app. A source-side wrapper may select a crate, build WASM and call the CLI on PATH. It must not reimplement runtime or validation logic. Pin the tested CLI version and artifact digest per platform for CI. Reject missing or incompatible tools with actionable setup instructions. Never silently download or run an unverified binary.
- Preserve ABI 1, source IDs, keys, grants and existing behavior. Keep the factory optional. Every default must be independently replaceable and direct SDK implementations must remain supported. Keep heavy dependencies in the host. Never treat a manifest or fixture as permission to access a network origin.
- Verify affected changes with both existing compiled guests, Test Source and FreeWebNovel, using deterministic offline fixtures. Exercise direct SDK builds separately. Check packaged bytes, manifest metadata, permissions and size. For compatibility changes also check upgrade, reopen and rollback with saved data. Never claim CLI parity for untested operations.
- Default automated tests to offline. Require explicit opt-in for live traffic. Keep secrets, cookies, personal data and raw response bodies out of diagnostics and committed fixtures. Use synthetic data. Never automate challenge solving or impersonation.

## Repository checks

- Keep native runtime dependencies out of the guest workspace. Use the existing Cargo lock and release profile. Keep selectors, source-specific parsing and configuration in their existing owners.
- Start with a failing behavior test. Run affected tests while iterating. Before a milestone run locked workspace tests, formatting, strict Clippy, WASM builds and packaging tests. Check the final optimized modules, not just native unit tests.
- Until a standalone CLI is available, report unavailable runtime checks explicitly. Never mark them passed because the guest compiled. A clean single-clone CI job with no app checkout is the acceptance test for standalone tooling.
