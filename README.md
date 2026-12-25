<!-- SPDX-FileCopyrightText: 2026 Progmasoft <support@progmasoft.com> -->
<!-- SPDX-FileCopyrightText: 2026 Canonique <contact@canonique.co> -->
<!-- SPDX-License-Identifier: EPL-2.0 -->

# Outil

Outil is a tool for build automation. A project describes its tasks in one file, `Outil.json5`, `Outil.yml` or
`Outil.um`, in the directory it belongs to; Outil reads that file and runs the tasks. A task names its inputs (`srcs`)
and its outputs (`gens`), and the values of the file can use templates written `${{ VARIABLE }}`. `Outil.json5` and
`Outil.yml` describe the same model with the same keys and values, and `Outil.um` is a program that describes it; a
directory holds one of them.

Outil is written in Rust, edition 2024. It reads `Outil.json5` through json5, `Outil.yml` through
[fyamloxide](https://github.com/Canonique/fyamloxide) and runs `Outil.um` through
[rUmka](https://github.com/Canonique/rumka).

The repository is a Cargo workspace of two crates:

| Crate | What it is |
| --- | --- |
| `outil` | the `outil` command: its command line, read by hand |
| `outil-core` | the Outil file, its model and templates, and running its tasks |

Outil reads the file and runs its tasks: their dependencies at the same time, then their commands in order through the
shell, `cmd.exe` on Windows and `sh` elsewhere, with `vars`, `env`, `requires`, `preconditions`, task calls, aliases,
internal tasks and `${{ }}` templates. A key of the format that this version does not carry out yet, such as `srcs` or
`includes`, is refused by name, so that nothing is skipped without a word.

The scalars of `Outil.yml` are typed by the core schema of YAML 1.2; aliases are refused, so no file can make Outil
expand a value again and again, and a key written twice is refused with both of its lines.

`Outil.um` is written in [Umka](https://github.com/vtereshkov/umka-lang), for tasks that need a loop or a condition;
[its page](docs/outil-um.md) lists what it can call. **Outil runs the program to read it**, even for `--list`, with
the rights of the user, so run `outil` only in projects you trust.

fyamloxide and rUmka come from Canonique's Cargo registry, `sparse+https://rustregistry.canonique.co/index/`, and
build their C libraries from source, so building Outil needs Rust 1.88 or later, CMake and a C compiler.

```sh
cargo test --workspace
cargo run -p outil -- --list
```

## Installing

Outil has no release yet. Releases will be on Canonique Storage at `storage.canoniqueapis.com/outil/<version>/`:
`.tar.xz` archives for Linux, macOS and FreeBSD and `.zip` archives for Windows, each beside its SHA-256 sums
(`.sha256sums`) and its CycloneDX SBOM (`.cdx.json`). The install scripts will be on `sh.canonique.co`:
`/posix/outil/install.sh`, `/powershell/outil/Install-Outil.ps1` and `/cmd/outil/install.cmd`. On Linux, Outil will
also install from the Canonique Linux Repositories on `canoniqueapis.com` (`apt.`, `dnf.`, `zypper.`, `pacman.`,
`apklinux.` and `nix.`).

## License

[EPL-2.0](LICENSE.txt). Progmasoft's own code is also covered by the [Progmasoft Patent Grant 1.1](PATENTS.md).
Participation follows the [Code of Conduct](CODE_OF_CONDUCT.md).
