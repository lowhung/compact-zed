# Release lifecycle

The Compact Zed extension and the `compact-lsp` language server are separate
packages with independent versions:

- The extension version is the SemVer value shared by `extension.toml`,
  `Cargo.toml`, and the root package entry in `Cargo.lock`.
- The server version is the version published by
  [`lowhung/compact-lsp`](https://github.com/lowhung/compact-lsp).
- The Zed registry entry must use the extension version from `extension.toml`.
  It does not use the server version.

A compatible server-only release does not require an extension version bump.
An extension bump is required when its Rust adapter, grammar, manifest, or
other packaged resources change.

## Managed server upgrades

The adapter resolves the server in this order:

1. Use `compact-lsp` from the worktree `PATH`.
2. Use `compact-language-server` from `PATH` as a temporary compatibility
   fallback.
3. Reuse the valid binary cached for the current Zed session.
4. Query the latest `lowhung/compact-lsp` GitHub release, including
   prereleases, and reuse or install its platform asset.

Before extraction, the adapter verifies the selected archive against its exact
entry in the release's `SHA256SUMS`. A successful installation is stored in a
directory named for the release version, and older managed installations are
removed only after the replacement is usable.

If the GitHub release lookup itself fails, the adapter can use the newest valid
managed installation already on disk. Missing assets, unsafe release version
names, extraction failures, and checksum mismatches fail closed instead of
silently selecting an unverified binary.

The release asset contract is:

| Platform | Asset |
| --- | --- |
| macOS Apple Silicon | `compact-lsp-macos-arm64.tar.gz` |
| macOS Intel | `compact-lsp-macos-x86_64.tar.gz` |
| Linux x86-64 | `compact-lsp-linux-x86_64.tar.gz` |
| Windows x86-64 | `compact-lsp-windows-x86_64.zip` |

Every compatible release must also publish `SHA256SUMS`. If this contract
changes, publish a compatible extension update before making the incompatible
server release the latest release.

## Publish a server release

1. Merge the reviewed server release candidate with green formatting, Clippy,
   tests, editor smoke tests, and release dry-run checks.
2. Create the reviewed, signed server version tag.
3. Verify all four platform archives, `SHA256SUMS`, checksums, provenance, and
   the native server version before treating the release as available.
4. Install this repository as a Zed development extension in a clean Zed
   profile with no server on `PATH`.
5. Open a Compact 0.33 workspace and confirm that Zed downloads the published
   asset, starts the server, and provides diagnostics and language features.

Do not move or reuse a published tag. If a server release is faulty, publish a
new signed patch release after validation.

## Publish an extension update

1. Update `CHANGELOG.md`.
2. Set the same new extension version in `extension.toml`, `Cargo.toml`, and
   the root `compact` package entry in `Cargo.lock`.
3. Run:

   ```sh
   cargo fmt --all -- --check
   cargo clippy --all-targets --locked -- -D warnings
   cargo test --all-targets --locked
   cargo build --release --locked --target wasm32-wasip2
   ```

4. Merge the reviewed, signed extension commit to a public branch.
5. In `zed-industries/extensions`, update the `extensions/compact` submodule to
   that branch commit and set `[compact].version` in `extensions.toml` to the
   exact `extension.toml` version.
6. Run `pnpm sort-extensions` and the registry repository's validation.
7. After the registry pull request is merged, install or update Compact from a
   clean Zed profile and repeat the Compact 0.33 smoke test.

Zed registry versions must not decrease. A rollback therefore ships as a new,
higher extension version containing the reverted implementation; the registry
entry must point to that new commit and version.

## Immediate rollback

To bypass a faulty managed server while a fixed release is prepared, configure
Zed to launch a known-good local binary:

```json
{
  "lsp": {
    "compact": {
      "binary": {
        "path": "/absolute/path/to/known-good/compact-lsp",
        "arguments": [],
        "env": {
          "COMPACT_TOOLCHAIN_VERSION": "0.33.0"
        }
      }
    }
  }
}
```

To test or temporarily use an older extension implementation, check out its
known-good commit and install that checkout with `zed: install dev extension`.
The development extension overrides the registry copy without changing the
published registry version.

Record the failing server or extension version, platform, Zed version, and
relevant `zed: open log` output before rolling forward with a fixed release.
