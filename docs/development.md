<!-- SPDX-FileCopyrightText: 2026 Progmasoft <support@progmasoft.com> -->
<!-- SPDX-FileCopyrightText: 2026 Canonique <contact@canonique.co> -->
<!-- SPDX-License-Identifier: EPL-2.0 -->

# Development

Outil needs Rust (`rust-toolchain.toml` names the version, and 1.88 is the oldest that works), and CMake and a C
compiler for libfyaml and Umka.

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo doc --workspace --no-deps
```

The end-to-end tests in `crates/outil/tests/` run the `outil` command on files in directories of their own, under
Cargo's `CARGO_TARGET_TMPDIR`. CI runs the tests on Linux, also with exactly the `rust-version` of `Cargo.toml`, and
on macOS every night, and rustfmt, Clippy (pedantic) and rustdoc as errors.
