// SPDX-FileCopyrightText: 2026 Canonique <contact@canonique.co>
// SPDX-License-Identifier: EPL-2.0

//! The `outil` command on programs in Umka.

mod common;

use common::*;

fn um(text: &str) -> Project {
    Project::with_file("Outil.um", text)
}

/// Runs a task of a program quietly, which must succeed, and gives its output.
fn output_of(project: &Project, arguments: &[&str]) -> String {
    let output = project.run(arguments);
    assert!(output.status.success(), "{}", stderr(&output));
    stdout(&output)
}

/// The error of a program that must fail, without the folder of the file.
fn error_of(text: &str) -> String {
    let project = um(text);
    let output = project.run(&["a"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let folder = project.path("").display().to_string();
    stderr(&output).trim_end().replace(&folder, "")
}

#[test]
fn a_program_describes_tasks() {
    let project = um(r#"import "std.um"

fn main() {
    outil::vars("WORD", "file")
    outil::vars("JOBS", 8)
    outil::vars("ON", true)
    outil::vars("HALF", 0.5)
    outil::vars("FILES", []str{"a.c", "b.c"})
    outil::vars("CONFIG", map[str]any{"host": "localhost", "port": 8080})
    outil::shVar("OUT", "echo from-command")
    outil::refVar("ALSO", "JOBS")

    all := outil::task("all").desc("Everything").summary("All of it")
    all.deps("first")
    all.cmd("echo ${{ WORD }} ${{ JOBS }} ${{ ON }} ${{ HALF }} ${{ FILES }}")
    all.cmd("echo ${{ CONFIG.host }}:${{ CONFIG.port }} ${{ OUT }} ${{ ALSO }}")
    for i := 0; i < 2; i++ {
        all.cmd("echo loop " + std::itoa(i))
    }
    all.call("say").vars("WORD", "call")
    all.call("say").refVar("WORD", "JOBS")
    all.cmd("exit 3", false, true)
    all.cmd("echo end")

    outil::task("first").cmd("echo first")
    outil::task("say").internal().aliases("tell").cmd("echo ${{ WORD }}")
}
"#);
    assert_eq!(
        output_of(&project, &["all", "-s"]),
        "first\nfile 8 true 0.5 a.c b.c\nlocalhost:8080 from-command 8\nloop 0\nloop 1\ncall\n8\nend\n"
    );
    assert_eq!(output_of(&project, &["--list"]), "* all  Everything\n");
    assert_eq!(output_of(&project, &["--summary", "all"]), "All of it\n");
    assert!(stderr(&project.run(&["tell"])).contains("is internal"));
}

#[test]
fn the_examples_of_the_page_run() {
    let page = include_str!("../../../docs/outil-um.md");
    let examples: Vec<&str> = page
        .split("```go\n")
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap())
        .collect();
    let [build, calls] = examples.as_slice() else {
        panic!("{} examples", examples.len())
    };
    assert_eq!(
        output_of(&um(build), &["--list"]),
        "* build  Compile the program\n"
    );
    let output = um(calls).run(&["all"]);
    assert_eq!(stdout(&output), "hello Ada\nhello Linus\n");
    assert_eq!(stderr(&output), "[greet] echo hello Linus\n");
}

#[test]
fn a_later_value_replaces_an_earlier_one() {
    let project = um(r#"fn main() {
    outil::vars("A", "first")
    outil::vars("A", "second")
    outil::task("a").vars("B", 1).vars("B", 2).cmd("echo ${{ A }} ${{ B }}")
}
"#);
    assert_eq!(output_of(&project, &["a", "-s"]), "second 2\n");
}

#[test]
fn requirements_and_preconditions_are_checked() {
    let project = um(r#"fn main() {
    outil::task("a").requireVar("MODE", {"debug", "release"}).requireVars("OUTIL_TEST_FROM_ENV").cmd("echo ran")
    outil::task("b").precondition("exit 1", "not today").cmd("echo ran")
    outil::task("c").precondition("exit 1").cmd("echo ran")
}
"#);
    let errors = |arguments: &[&str]| stderr(&project.run(arguments));
    assert!(errors(&["a", "MODE=x"]).contains("MODE is `x`, not one of debug, release"));
    assert!(errors(&["a", "MODE=debug"]).contains("needs the variable OUTIL_TEST_FROM_ENV"));
    assert!(errors(&["b"]).contains("task `b`: not today"));
    assert!(errors(&["c"]).contains("task `c`: `exit 1` failed"));
    assert_eq!(
        output_of(
            &project,
            &["a", "-s", "MODE=release", "OUTIL_TEST_FROM_ENV=1"]
        ),
        "ran\n"
    );
}

#[test]
fn a_program_reads_files_and_modules_of_its_folder() {
    let project = um(r#"import (
    "std.um"
    "lib/more.um"
)

fn main() {
    file, err := std::fopen("names.txt", "r")
    std::exitif(err)
    text, err2 := std::freadall(file)
    std::exitif(err2)
    std::fclose(file)
    outil::task("names").cmd("echo " + std::trim(str(text)))
    more::add()
}
"#);
    std::fs::create_dir(project.path("lib")).unwrap();
    std::fs::create_dir(project.path("below")).unwrap();
    std::fs::write(project.path("names.txt"), "one two\n").unwrap();
    // A module of the project imports the module `outil` itself.
    std::fs::write(
        project.path("lib/more.um"),
        "import \"outil.um\"\nfn add*() { outil::task(\"more\").cmd(\"echo more\") }\n",
    )
    .unwrap();
    // From a folder below, the program still runs in its own.
    let run = |task: &str| stdout(&run_in(&project.path("below"), &[task, "-s"]));
    assert_eq!(run("names"), "one two\n");
    assert_eq!(run("more"), "more\n");
}

#[test]
fn the_system_has_the_names_of_the_templates() {
    let project = um(r#"fn main() {
    outil::task("a").cmd("echo " + outil::os() + "-" + outil::arch() + " ${{ OS() }}-${{ ARCH() }}")
}
"#);
    let text = output_of(&project, &["a", "-s"]);
    let (program, template) = text.trim_end().split_once(' ').unwrap();
    assert_eq!(program, template);
}

#[test]
fn errors_name_the_line_of_the_program() {
    let cases = [
        // Found by Umka's compiler, with the column as written.
        (
            "fn main() {\n    t := outil::task(\"a\")\n    t.descc(\"x\")\n}\n",
            "Outil.um:3:7: Unknown field descc",
        ),
        (
            "import \"std.um\"; fn main() { wrong() }\n",
            "Outil.um:1:30: Unknown identifier wrong",
        ),
        // Found by Outil when the call is made.
        (
            "fn add(name: str) {\n    outil::task(name)\n}\nfn main() {\n    add(\"a\")\n    add(\"a\")\n}\n",
            "Outil.um:2: there is a task `a` already",
        ),
        (
            "fn main() {\n    outil::task(\"a\").aliases(\"b\")\n    outil::task(\"b\")\n}\n",
            "Outil.um:3: there is a task `b` already",
        ),
        (
            "fn main() {\n    outil::task(\"not a name\")\n}\n",
            "Outil.um:2: `not a name` is not a task name",
        ),
        (
            "fn main() {\n    outil::vars(\"1A\", 1)\n}\n",
            "Outil.um:2: `1A` is not a variable name",
        ),
        (
            "fn main() {\n    outil::vars(\"A\", null)\n}\n",
            "Outil.um:2: A: a variable is a string, a bool, a number, a list, or a map of them",
        ),
        (
            "fn main() {\n    outil::vars(\"A\", map[int]str{1: \"x\"})\n}\n",
            "Outil.um:2: A: the keys of a map are strings",
        ),
        (
            "fn main() {\n    t := new(outil::Task)\n    t.desc(\"x\")\n}\n",
            "Outil.um:3: a Task is made by outil::task()",
        ),
        (
            "fn main() {\n    c := new(outil::Call)\n    c.silent()\n}\n",
            "Outil.um:3: a Call is made by dep() or call()",
        ),
        // Found when the program has ended, at the line of the call.
        (
            "fn main() {\n    a := outil::task(\"a\")\n    a.deps(\"later\")\n    a.dep(\"never\")\n    outil::task(\"later\")\n}\n",
            "Outil.um:4: the task `a` calls `never`, which is no task",
        ),
        // The program's own end.
        (
            "import \"std.um\"\nfn main() {\n    std::assert(false, \"no compiler\")\n}\n",
            "Outil.um:3: Assertion failed: no compiler",
        ),
        (
            "fn main() {\n    exit(0)\n}\n",
            "Outil.um:2: the program ended itself with exit(0)",
        ),
        (
            "fn start() {}\n",
            "Outil.um: the program has no function `main`",
        ),
    ];
    for (text, expected) in cases {
        let error = error_of(text);
        assert!(
            error.starts_with(&format!("outil: {expected}")),
            "{text}{error}"
        );
    }
}

#[test]
fn what_is_not_carried_out_yet_is_refused_by_name() {
    for call in [
        "outil::dotenv(\".env\")",
        "outil::include(\"docs\", \"./docs\", true)",
        "outil::task(\"a\").srcs(\"src/**\")",
        "outil::task(\"a\").defer(\"rm x\")",
    ] {
        let error = error_of(&format!("fn main() {{\n    {call}\n}}\n"));
        assert!(
            error.contains("Outil.um:2: ") && error.contains("is part of the format"),
            "{call}: {error}"
        );
    }
}

#[test]
fn a_warning_does_not_stop_the_tasks() {
    let project = um("fn main() {\n    unused := 1\n    outil::task(\"a\").cmd(\"echo ran\")\n}\n");
    let output = project.run(&["a", "-s"]);
    assert_eq!(stdout(&output), "ran\n");
    let warning = stderr(&output);
    assert!(warning.contains("Outil.um:2:") && warning.contains("unused"));
}

#[test]
fn a_program_beside_another_file_is_refused() {
    let project = um("fn main() {}\n");
    std::fs::write(project.path("Outil.json5"), "{ tasks: {} }").unwrap();
    assert!(
        stderr(&project.run(&[]))
            .contains("holds Outil.json5 and Outil.um; a directory holds one Outil file")
    );
}

#[test]
fn an_error_of_a_module_keeps_its_own_column() {
    let project = um("import \"more.um\"\nfn main() { more::add() }\n");
    std::fs::write(project.path("more.um"), "fn add*() { wrong() }\n").unwrap();
    let error = stderr(&project.run(&["a"]));
    assert!(
        error.contains("more.um:1:13: Unknown identifier wrong"),
        "{error}"
    );
}

#[test]
fn a_program_may_import_the_module_under_another_name() {
    let project = um("import o = \"outil.um\"\nfn main() { o::task(\"a\").cmd(\"echo ran\") }\n");
    assert_eq!(output_of(&project, &["a", "-s"]), "ran\n");
}

#[test]
fn a_file_that_is_no_native_module_stops_nothing() {
    let project = um("import \"more.um\"\nfn main() { more::add() }\n");
    std::fs::write(
        project.path("more.um"),
        "import \"outil.um\"\nfn add*() { outil::task(\"a\").cmd(\"echo ran\") }\n",
    )
    .unwrap();
    std::fs::write(project.path("more.umi"), "not a library").unwrap();
    assert_eq!(output_of(&project, &["a", "-s"]), "ran\n");
    // A function that no library has is an error of the program.
    std::fs::write(
        project.path("more.um"),
        "fn missing(): int\nfn add*() { missing() }\n",
    )
    .unwrap();
    let output = project.run(&["a"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("missing"), "{}", stderr(&output));
}
