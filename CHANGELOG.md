# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Documented local `compact-lsp` testing through Zed's binary override.
- Documented extension and server release, upgrade, and rollback procedures.
- Added CI checks for formatting, linting, tests, and the Zed WASI build.

### Changed

- Prefer the `compact-lsp` executable while retaining the legacy server name as
  a fallback.
- Updated the Tree-sitter grammar to the revision used by `compact-lsp` for
  Compact 0.33.
- Updated the Zed extension API and WASI build target for current Zed releases.
