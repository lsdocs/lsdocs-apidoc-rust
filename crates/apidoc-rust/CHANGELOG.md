# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/lsdocs/lsdocs-apidoc-rust/compare/lsdocs-apidoc-rust/v0.1.0...lsdocs-apidoc-rust/v0.2.0) - 2026-12-19

### Added

- [**breaking**] rust vocabulary with rustdoc's role meanings ([#27](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/27))
- the lsdocs-apidoc-rust executable ([#23](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/23))
- record where doc comment lines are ([#21](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/21))

### Fixed

- a README for the PyPI package ([#26](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/26))
- no panic for an item line past the file's end ([#22](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/22))

### Other

- apidoc's hooks in the generate stage, with priorities ([#20](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/20))
- apidoc's stages ([#19](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/19))
- [**breaking**] collections and typed syntax items ([#18](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/18))
- build on the hook API ([#16](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/16))
- *(apidoc-rust)* protocol 1.0-rc.1, project root in tests ([#12](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/12))
- parse with lsdocs-parser-markdown's myst dialect ([#10](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/10))

## [0.1.0](https://github.com/lsdocs/lsdocs-apidoc-rust/releases/tag/lsdocs-apidoc-rust/v0.1.0) - 2026-11-22

### Added

- release automation ([#3](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/3))
- *(apidoc-plugin)* reject unknown settings
- *(host)* plugin settings in .config/ (Phase 13)
- *(apidoc-rust)* Rust API documentation from rustdoc's JSON (Phase 12c)

### Fixed

- settings of the wrong kind are errors; stale options wording

### Other

- tooling configs in .config/; reusable CI ([#1](https://github.com/lsdocs/lsdocs-apidoc-rust/pull/1))
- README, AGENTS.md; the nightly named in this repository's files
- plugin settings in .config/
