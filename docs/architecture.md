<!-- SPDX-FileCopyrightText: 2026 Progmasoft <support@progmasoft.com> -->
<!-- SPDX-FileCopyrightText: 2026 Canonique <contact@canonique.co> -->
<!-- SPDX-License-Identifier: EPL-2.0 -->

# Architecture

## Crates

| Crate | What it is |
| --- | --- |
| `outil` | The command: its command line, read by hand, and `main` |
| `outil-core` | The Outil file, its model and templates, and running its tasks |

[fyamloxide](https://github.com/Canonique/fyamloxide), which reads the YAML, and
[rUmka](https://github.com/Canonique/rumka), which runs `Outil.um`, come from Canonique's Cargo registry;
`.cargo/config.toml` names it.

## From a file to tasks

1. `outil-core` finds `Outil.json5`, `Outil.yml` or `Outil.um` in the directory or above it; two in one directory are
   an error.
2. The text becomes `Value`s: JSON5 through the json5 crate (`value.rs`), YAML through fyamloxide (`yaml.rs`),
   which types scalars by the core schema of YAML 1.2 and refuses aliases. Both refuse a key written twice, naming
   both lines.
3. `model.rs` reads the values into a `File` of tasks, variables and commands, refusing unknown keys and naming the
   keys of the format this version does not carry out.
4. An `Outil.um` takes the place of steps 2 and 3: `um.rs` runs it in its own directory, with the module `outil`
   (`outil.um`) in front of its imports, on the same line. The functions of the module check each call and add it to
   the `File`; what a task calls is looked up when the program has ended.
5. `run.rs` runs a task: its dependencies at the same time, then its checks, then its commands in order through the
   shell, `cmd.exe` on Windows and `sh` elsewhere. `template.rs` writes the `${{ }}` templates of each string.
