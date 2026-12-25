<!-- SPDX-FileCopyrightText: 2026 Canonique <contact@canonique.co> -->
<!-- SPDX-License-Identifier: EPL-2.0 -->

# Outil.um

`Outil.um` describes the tasks of a project as a program in [Umka](https://github.com/vtereshkov/umka-lang), a small,
statically typed language. It is for projects whose tasks need a loop, a condition or a file to be written down; it
describes the same model as `Outil.json5` and `Outil.yml`, and a directory holds one of the three.

**Outil runs the program to read it**, also for `outil --list` and `outil --summary`. It is not a sandbox: the program
can read and write files, start commands and load native modules (`.umi`) that lie beside it. Run `outil` only in
projects you trust, as with `make`.

```go
import "std.um"

fn main() {
    outil::vars("BUILD_DIR", "build")
    outil::vars("MODE", "debug")
    outil::shVar("COMMIT", "git rev-parse --short HEAD")
    outil::env("CC", "clang")

    outil::task("default").deps("build")

    build := outil::task("build")
    build.desc("Compile the program")
    build.requireVar("MODE", {"debug", "release"})
    build.cmd("mkdir -p ${{ BUILD_DIR }}")
    build.cmd("$CC -o ${{ BUILD_DIR }}/app${{ exeExt() }} src/*.c")

    test := outil::task("test").deps("build")
    for _, suite in []str{"unit", "integration"} {
        test.cmd("${{ BUILD_DIR }}/app --suite=" + suite)
    }

    if std::getenv("CI") != "" {
        build.env("CFLAGS", "-Werror")
    }
}
```

## The program

- It has a function `main`, which Outil calls. The tasks run after `main` has returned.
- The module `outil` is there without an `import`. A module of the project's own that uses it writes
  `import "outil.um"`.
- It runs in the directory of `Outil.um`, wherever `outil` was started. Paths and imports start there.
- A call is checked when it is made, and an error names the line of the program. A task may call one that is
  described later.
- `${{ }}` templates are written when a task runs, not when the program does.
- A variable, or a text such as `desc`, that is given twice has the later value.

## `outil::`

| Function | Meaning |
| --- | --- |
| `task(name)` | a new task, a `^Task` |
| `vars(name, value)` | a variable of every task: a string, a bool, a number, a list, or a map such as `map[str]any{"port": 8080}` |
| `shVar(name, command)` | a variable that is the output of a command |
| `refVar(name, target)` | a variable that is the value of another one |
| `env(name, value)`, `shEnv(name, command)`, `refEnv(name, target)` | the same for the environment of the commands |
| `silent(on = true)` | do not print the commands before they run |
| `os()`, `arch()` | the system and the architecture, as `${{ OS() }}` and `${{ ARCH() }}` write them, such as `linux` and `amd64` |

## Tasks

Every method but `dep` and `call` returns the task, so calls can be chained.

| Method | Meaning |
| --- | --- |
| `cmd(command, silent = false, ignoreError = false)` | a command, after those before it |
| `call(name)` | a call of another task in the place of a command; returns a `^Call` |
| `deps(names...)` | tasks that run before the commands, at the same time as each other |
| `dep(name)` | one such task; returns a `^Call` |
| `desc(text)`, `summary(text)`, `label(text)` | the line of `--list`, the text of `--summary`, the name in the output |
| `aliases(names...)` | other names of the task |
| `dir(path)` | the directory of its commands, relative to that of the file |
| `vars`, `shVar`, `refVar`, `env`, `shEnv`, `refEnv` | as above, for this task |
| `requireVar(name, values)` | a variable that must be set to one of the values |
| `requireVars(names...)` | variables that must be set |
| `precondition(command, message = "")` | a command that must succeed before the task runs |
| `silent(on = true)`, `internal(on = true)`, `ignoreError(on = true)` | as the keys of the other formats |

A `^Call` has `vars`, `shVar`, `refVar` and `silent`, for this call only:

```go
fn main() {
    outil::task("greet").internal().cmd("echo hello ${{ NAME }}")
    all := outil::task("all")
    all.dep("greet").vars("NAME", "Ada").silent()
    all.call("greet").vars("NAME", "Linus")
}
```

What this version of Outil does not carry out yet, such as `srcs`, `defer` or `include`, is refused by name, at its
line.
