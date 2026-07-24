# Zed Compact

Provides Compact 0.33 syntax highlighting and language-server support for the
[Zed](https://zed.dev) editor.

## Language server installation

The extension automatically downloads the latest compatible
[`compact-lsp`](https://github.com/lowhung/compact-lsp) release for macOS
(Apple Silicon and Intel), Linux x86_64, or Windows x86_64. It verifies the
published SHA-256 checksum before extracting and caching the executable.

An executable on `PATH` takes precedence over the managed installation. The
extension temporarily retains `compact-language-server` as a compatibility
fallback, but new installations should use `compact-lsp`.

Developing the extension itself requires Rust installed through `rustup` and
the current Zed WASI target:

```sh
rustup target add wasm32-wasip2
```

## Test a local compact-lsp build

Build the language server:

```sh
git clone https://github.com/lowhung/compact-lsp.git
cd compact-lsp
cargo build --release --locked
```

Install this repository as a Zed development extension using
`zed: install dev extension`, then point the `compact` adapter at the local
binary in either your global Zed settings or a project's `.zed/settings.json`:

```json
{
  "languages": {
    "Compact": {
      "language_servers": ["compact"],
      "semantic_tokens": "combined"
    }
  },
  "lsp": {
    "compact": {
      "binary": {
        "path": "/absolute/path/to/compact-lsp/target/release/compact-lsp",
        "arguments": [],
        "env": {
          "COMPACT_TOOLCHAIN_VERSION": "0.33.0"
        }
      }
    }
  }
}
```

Open a `.compact` file and use `zed: open log` if the server does not start.

## Releases and rollback

The Zed extension and `compact-lsp` use independent versions. See
[RELEASING.md](RELEASING.md) for the release order, version synchronization
rules, managed-server upgrade behavior, and rollback procedures.
