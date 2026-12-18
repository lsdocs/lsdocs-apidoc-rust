# lsdocs-apidoc-rust

First-party plugin documenting Rust crates from rustdoc's JSON output. A plugin of [lsdocs](https://lsdocs.github.io), the documentation processor: what it does and its settings are in [Built-in plugins](https://lsdocs.github.io/plugins/#apidoc-rust).

## The executable

lsdocs has the plugin built in. The `lsdocs-apidoc-rust` executable is
the same plugin on its own, for a version other than the one built into
lsdocs: install it with `cargo binstall lsdocs-apidoc-rust`,
`pip install lsdocs-apidoc-rust` or
`npm install -g @lsdocs/apidoc-rust`, then use it in place of the
built-in with

```toml
[[plugins]]
name = "apidoc-rust"
command = ["lsdocs-apidoc-rust", "run-plugin"]
```

It has no commands; `--version` prints the plugin's version and protocol
version. At run time it needs what the built-in needs, and the release
builds do not bundle it: `cargo` and `rustup` on the PATH and the
nightly toolchain the plugin names (`rustup toolchain install
nightly-2026-11-14 --profile minimal`), or the `toolchain` setting's.

Source: https://github.com/lsdocs/lsdocs-apidoc-rust. License: Apache-2.0 OR MIT.
