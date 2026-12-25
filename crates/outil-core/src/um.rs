// SPDX-FileCopyrightText: 2026 Canonique <contact@canonique.co>
// SPDX-License-Identifier: EPL-2.0

//! `Outil.um`: a program in Umka that describes the tasks, run through rUmka.
//!
//! Outil gives the program the module `outil` (`outil.um`), whose functions
//! add to the model. Each call is checked when it is made, so that an error
//! names the line of the program. **Reading the file runs it**, with files,
//! commands and native modules: it is code of the project, like a `Makefile`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rumka::{Builder, Context, Error, ErrorKind, Frame, Interpreter, Location};

use crate::model::{
    Command, File, Precondition, Requirement, Task, TaskCall, Variable, calls_a_task, is_task_name,
    is_variable_name, not_yet,
};
use crate::template::{arch_name, os_name};
use crate::value::Value;

/// The module `outil`, in Umka.
const MODULE: &str = include_str!("outil.um");
/// The name of that module, which `import` takes.
const MODULE_NAME: &str = "outil.um";

/// Where a call of a task is kept in its task.
#[derive(Clone, Copy)]
enum CallPlace {
    Dependency(usize),
    Command(usize),
}

/// The model while the program describes it.
#[derive(Default)]
struct Description {
    file: File,
    /// The calls that `dep` and `call` returned, by their number.
    calls: Vec<(usize, CallPlace)>,
    /// The tasks called, each with its caller and the place of the call. They
    /// are looked up when all tasks are there.
    called: Vec<(String, String, Option<Location>)>,
}

type Checked<T> = Result<T, String>;

/// The strings of a call, as many as the module passes.
fn exactly<const N: usize>(args: Vec<String>) -> Checked<[String; N]> {
    args.try_into()
        .map_err(|args: Vec<String>| format!("expected {N} strings, found {}", args.len()))
}

/// The value of a variable, from what the program gave.
fn value_of(value: rumka::Value) -> Checked<Value> {
    Ok(match value {
        rumka::Value::Bool(value) => Value::Bool(value),
        rumka::Value::Int(value) => Value::Integer(value),
        rumka::Value::UInt(value) => {
            Value::Integer(i64::try_from(value).map_err(|_| format!("{value} is too large"))?)
        }
        rumka::Value::Real(value) if value.is_finite() => Value::Float(value),
        rumka::Value::Real(_) => {
            return Err("infinities and NaN are not values of an Outil file".to_owned());
        }
        rumka::Value::Char(value) => Value::String(char::from(value).to_string()),
        rumka::Value::Str(value) => Value::String(value),
        rumka::Value::Array(items) => {
            Value::Array(items.into_iter().map(value_of).collect::<Checked<_>>()?)
        }
        rumka::Value::Map(entries) => Value::Object(
            entries
                .into_iter()
                .map(|(key, item)| match key {
                    rumka::Value::Str(key) => Ok((key, value_of(item)?)),
                    _ => Err("the keys of a map are strings".to_owned()),
                })
                .collect::<Checked<_>>()?,
        ),
        _ => {
            return Err(
                "a variable is a string, a bool, a number, a list, or a map of them".to_owned(),
            );
        }
    })
}

/// Sets a variable, in the place of an earlier one with the name.
fn set_variable(
    variables: &mut Vec<(String, Variable)>,
    name: String,
    variable: Variable,
) -> Checked<()> {
    if !is_variable_name(&name) {
        return Err(format!("`{name}` is not a variable name"));
    }
    match variables.iter_mut().find(|(known, _)| *known == name) {
        Some((_, known)) => *known = variable,
        None => variables.push((name, variable)),
    }
    Ok(())
}

impl Description {
    fn new_task(&mut self, name: String) -> Checked<i64> {
        if !is_task_name(&name) {
            return Err(format!("`{name}` is not a task name"));
        }
        self.check_free(&name)?;
        self.file.tasks.push((name, Task::default()));
        number(self.file.tasks.len())
    }

    fn check_free(&self, name: &str) -> Checked<()> {
        match self.file.task(name) {
            Some(_) => Err(format!("there is a task `{name}` already")),
            None => Ok(()),
        }
    }

    fn task(&mut self, id: i64) -> Checked<&mut Task> {
        index(id)
            .and_then(|id| self.file.tasks.get_mut(id))
            .map(|(_, task)| task)
            .ok_or_else(no_task)
    }

    /// The name of a task, for messages.
    fn name(&self, id: i64) -> Checked<String> {
        index(id)
            .and_then(|id| self.file.tasks.get(id))
            .map(|(name, _)| name.clone())
            .ok_or_else(no_task)
    }

    fn call(&mut self, id: i64) -> Checked<&mut TaskCall> {
        let (owner, place) = index(id)
            .and_then(|id| self.calls.get(id))
            .copied()
            .ok_or_else(|| "a Call is made by dep() or call()".to_owned())?;
        let task = &mut self.file.tasks[owner].1;
        match place {
            CallPlace::Dependency(index) => Ok(&mut task.deps[index]),
            CallPlace::Command(index) => match &mut task.cmds[index] {
                Command::Call(call) => Ok(call),
                Command::Shell { .. } => unreachable!("commands are only added"),
            },
        }
    }

    /// Keeps the name a task calls, to be looked up in the end.
    fn note(&mut self, id: i64, target: &str, at: Option<Location>) -> Checked<()> {
        if target.is_empty() {
            return Err("a call names no task".to_owned());
        }
        let owner = self.name(id)?;
        self.called.push((owner, target.to_owned(), at));
        Ok(())
    }

    fn new_call(
        &mut self,
        task: i64,
        kind: &str,
        name: String,
        at: Option<Location>,
    ) -> Checked<i64> {
        self.note(task, &name, at)?;
        let call = TaskCall {
            task: name,
            ..TaskCall::default()
        };
        let caller = self.task(task)?;
        let place = if kind == "dep" {
            caller.deps.push(call);
            CallPlace::Dependency(caller.deps.len() - 1)
        } else {
            caller.cmds.push(Command::Call(call));
            CallPlace::Command(caller.cmds.len() - 1)
        };
        let task = index(task).ok_or_else(no_task)?;
        self.calls.push((task, place));
        number(self.calls.len())
    }

    /// The variables a call sets: of the file when `id` is negative.
    fn variables(&mut self, what: &str, id: i64) -> Checked<&mut Vec<(String, Variable)>> {
        let environment = matches!(what, "env" | "shEnv" | "refEnv");
        Ok(match what {
            "callVars" | "callShVar" | "callRefVar" => &mut self.call(id)?.vars,
            _ if id < 0 && environment => &mut self.file.env,
            _ if id < 0 => &mut self.file.vars,
            _ if environment => &mut self.task(id)?.env,
            _ => &mut self.task(id)?.vars,
        })
    }

    /// A function whose arguments are strings.
    fn text(
        &mut self,
        what: &str,
        id: i64,
        args: Vec<String>,
        at: Option<&Location>,
    ) -> Checked<()> {
        match what {
            "shVar" | "shEnv" | "callShVar" => {
                let [name, command] = exactly(args)?;
                set_variable(self.variables(what, id)?, name, Variable::Shell(command))?;
            }
            "refVar" | "refEnv" | "callRefVar" => {
                let [name, target] = exactly(args)?;
                set_variable(self.variables(what, id)?, name, Variable::Reference(target))?;
            }
            "desc" | "summary" | "label" | "dir" => {
                let [text] = exactly(args)?;
                let task = self.task(id)?;
                let field = match what {
                    "desc" => &mut task.desc,
                    "summary" => &mut task.summary,
                    "label" => &mut task.label,
                    _ => &mut task.dir,
                };
                *field = Some(text);
            }
            "aliases" => {
                for alias in args {
                    self.check_free(&alias)?;
                    self.task(id)?.aliases.push(alias);
                }
            }
            "deps" => {
                for name in args {
                    self.note(id, &name, at.cloned())?;
                    self.task(id)?.deps.push(TaskCall {
                        task: name,
                        ..TaskCall::default()
                    });
                }
            }
            _ => self.check(what, id, args)?,
        }
        Ok(())
    }

    /// What must hold before a task runs.
    fn check(&mut self, what: &str, id: i64, args: Vec<String>) -> Checked<()> {
        match what {
            "precondition" => {
                let [sh, message] = exactly(args)?;
                self.task(id)?.preconditions.push(Precondition {
                    sh,
                    msg: Some(message).filter(|message| !message.is_empty()),
                });
            }
            "requireVar" => {
                let mut args = args.into_iter();
                let name = args.next().unwrap_or_default();
                if !is_variable_name(&name) {
                    return Err(format!("`{name}` is not a variable name"));
                }
                self.task(id)?.requires.push(Requirement {
                    name,
                    allowed: args.collect(),
                });
            }
            _ => return Err(format!("no function {what}()")),
        }
        Ok(())
    }

    fn flag(&mut self, what: &str, id: i64, on: bool) -> Checked<()> {
        match what {
            "callSilent" => self.call(id)?.silent = on,
            "silent" if id < 0 => self.file.silent = on,
            "silent" => self.task(id)?.silent = on,
            "internal" => self.task(id)?.internal = on,
            "ignoreError" => self.task(id)?.ignore_error = on,
            _ => return Err(format!("no function {what}()")),
        }
        Ok(())
    }

    /// The model, once the program has ended.
    fn finish(self) -> Result<File, Failure> {
        for (owner, target, at) in &self.called {
            if !calls_a_task(&self.file, target) {
                return Err(Failure {
                    at: at.clone(),
                    message: format!("the task `{owner}` calls `{target}`, which is no task"),
                });
            }
        }
        Ok(self.file)
    }
}

fn no_task() -> String {
    "a Task is made by outil::task()".to_owned()
}

/// The number of the last of so many tasks or calls. They count from 1, so
/// that a `Task` the program made itself, with 0 in it, names none.
fn number(count: usize) -> Checked<i64> {
    i64::try_from(count).map_err(|error| error.to_string())
}

/// The index of what a number names.
fn index(number: i64) -> Option<usize> {
    usize::try_from(number).ok()?.checked_sub(1)
}

/// What is wrong, and where in the program.
struct Failure {
    at: Option<Location>,
    message: String,
}

/// The modules that are not the project's: Outil's own and Umka's.
const GIVEN_MODULES: [&str; 5] = [MODULE_NAME, "std.um", "fnc.um", "mat.um", "utf8.um"];

/// The first place in the project's own program: the line that made a call,
/// not that of the module it called.
fn own_line(stack: &[Frame]) -> Option<Location> {
    let frame = stack
        .iter()
        .find(|frame| !GIVEN_MODULES.contains(&frame.file.as_str()))?;
    Some(Location {
        file: frame.file.clone(),
        line: frame.line,
        column: None,
        function: Some(frame.function.clone()),
    })
}

/// The functions of the module `outil`, on a model they share.
fn register(builder: Builder, model: &Rc<RefCell<Description>>) -> Builder {
    let of = || Rc::clone(model);
    let (tasks, calls, texts, values, flags, commands) = (of(), of(), of(), of(), of(), of());
    builder
        .register("outilOs", || os_name().to_owned())
        .register("outilArch", || arch_name().to_owned())
        .register("outilNotYet", |name: String| -> Checked<()> {
            Err(not_yet(&format!("{name}()")))
        })
        .register("outilTask", move |name: String| {
            tasks.borrow_mut().new_task(name)
        })
        .register_with_context(
            "outilCall",
            move |context: &Context<'_>, task: i64, kind: String, name: String| {
                let at = own_line(&context.call_stack());
                calls.borrow_mut().new_call(task, &kind, name, at)
            },
        )
        .register_with_context(
            "outilText",
            move |context: &Context<'_>, what: String, id: i64, args: Vec<String>| {
                let at = own_line(&context.call_stack());
                texts.borrow_mut().text(&what, id, args, at.as_ref())
            },
        )
        .register(
            "outilValue",
            move |what: String, id: i64, name: String, value: rumka::Value| -> Checked<()> {
                let value = value_of(value).map_err(|error| format!("{name}: {error}"))?;
                let mut model = values.borrow_mut();
                set_variable(model.variables(&what, id)?, name, Variable::Static(value))
            },
        )
        .register("outilFlag", move |what: String, id: i64, on: bool| {
            flags.borrow_mut().flag(&what, id, on)
        })
        .register(
            "outilCommand",
            move |id: i64, cmd: String, silent: bool, ignore_error: bool| -> Checked<()> {
                commands.borrow_mut().task(id)?.cmds.push(Command::Shell {
                    cmd,
                    silent,
                    ignore_error,
                });
                Ok(())
            },
        )
}

/// The program with the import of the module `outil`, and what that moved.
struct Injected {
    source: String,
    /// Where text was added: the line and the column there, both from 1, and
    /// how many columns it took.
    added: Vec<(u32, u32, u32)>,
}

impl Injected {
    /// The column of the program as written, from the one Umka gives.
    fn column(&self, line: u32, column: u32) -> u32 {
        // Each column is that of the text with what was added before it.
        self.added
            .iter()
            .rev()
            .filter(|(at_line, at, _)| *at_line == line && *at < column)
            .fold(column, |column, (_, at, width)| {
                column.saturating_sub(*width).max(*at)
            })
    }
}

/// Where white space and comments end.
fn skip_blank(text: &str, mut index: usize) -> usize {
    loop {
        let rest = &text[index..];
        let trimmed = rest.trim_start();
        index += rest.len() - trimmed.len();
        index += if trimmed.starts_with("//") {
            trimmed.find('\n').unwrap_or(trimmed.len())
        } else if trimmed.starts_with("/*") {
            trimmed.find("*/").map_or(trimmed.len(), |end| end + 2)
        } else {
            return index;
        };
    }
}

/// Where a string literal that starts at an offset ends.
fn string_end(text: &str, start: usize) -> Option<usize> {
    let mut escaped = false;
    for (offset, character) in text[start + 1..].char_indices() {
        match character {
            '\n' => return None,
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(start + 1 + offset + 1),
            _ => {}
        }
    }
    None
}

/// Adds the import of the module `outil` to a program, without moving a line.
///
/// Umka takes one `import` clause in a file, at its start, so the module joins
/// the clause the file has. A program that imports it itself, under a name of
/// its choice, stays as it is, since Umka imports a module once; so does one
/// whose clause is malformed, which Umka reports.
fn inject(text: &str) -> Injected {
    let start = skip_blank(text, 0);
    let is_import = text[start..].strip_prefix("import").is_some_and(|rest| {
        !rest.starts_with(|next: char| next.is_ascii_alphanumeric() || next == '_')
    });
    let edits = if is_import {
        join_clause(text, start + "import".len())
    } else {
        Some((start, format!("import \"{MODULE_NAME}\"; "), None))
    };
    let Some((at, added, close)) = edits else {
        return Injected {
            source: text.to_owned(),
            added: Vec::new(),
        };
    };
    let end = close.unwrap_or(at);
    let mut source = String::with_capacity(text.len() + added.len() + 1);
    let mut places = Vec::new();
    let mut add = |source: &mut String, added: &str| {
        let line = source.rsplit('\n').next().unwrap_or_default();
        let position = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        places.push((
            position(source.matches('\n').count() + 1),
            position(line.chars().count() + 1),
            position(added.len()),
        ));
        source.push_str(added);
    };
    source.push_str(&text[..at]);
    add(&mut source, &added);
    source.push_str(&text[at..end]);
    if close.is_some() {
        add(&mut source, ")");
    }
    source.push_str(&text[end..]);
    Injected {
        source,
        added: places,
    }
}

/// What to add to an import clause whose items start at an offset: where, the
/// text, and where to close the parenthesis it opens, if it opens one.
fn join_clause(text: &str, items: usize) -> Option<(usize, String, Option<usize>)> {
    let first = skip_blank(text, items);
    let grouped = text[first..].starts_with('(');
    let mut index = first + usize::from(grouped);
    loop {
        index = skip_blank(text, index);
        match text[index..].chars().next()? {
            '"' => {
                let end = string_end(text, index)?;
                if text[index + 1..end - 1] == *MODULE_NAME {
                    return None;
                }
                index = end;
                if !grouped {
                    return Some((first, format!("(\"{MODULE_NAME}\"; "), Some(end)));
                }
            }
            ')' if grouped => return Some((first + 1, format!("\"{MODULE_NAME}\"; "), None)),
            next => index += next.len_utf8(),
        }
    }
}

/// The folder of the process while a program is read, put back when dropped.
struct Folder {
    previous: PathBuf,
}

impl Folder {
    fn enter(folder: &Path) -> std::io::Result<Self> {
        let previous = std::env::current_dir()?;
        std::env::set_current_dir(folder)?;
        Ok(Folder { previous })
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // A folder that was removed meanwhile cannot be entered again.
        let _ = std::env::set_current_dir(&self.previous);
    }
}

/// Lets a program import native modules.
#[allow(unsafe_code)]
fn with_native_modules(builder: Builder) -> Builder {
    // SAFETY: Umka loads the `.umi` libraries beside the modules of the
    // program. They are code of the project, as the program is, which runs
    // with the rights of its user and may start any command: running a project's
    // Outil.um means trusting both.
    unsafe { builder.native_modules(true) }
}

/// Runs a program and gives the model it describes, with Umka's warnings.
fn describe(name: &str, program: &Injected) -> Result<(File, Vec<String>), Failure> {
    let model = Rc::new(RefCell::new(Description::default()));
    let builder = Interpreter::builder()
        .args([name])
        .file_system(true)
        .module(MODULE_NAME, MODULE);
    let builder = register(with_native_modules(builder), &model);
    let failure = |error: &Error| failure(name, error, program);
    let interpreter = builder
        .compile(name, &program.source)
        .map_err(|error| failure(&error))?;
    let warnings = interpreter
        .warnings()
        .iter()
        .filter(|warning| warning.location.file != MODULE_NAME)
        .map(ToString::to_string)
        .collect();
    let main = interpreter.function("main").map_err(|_| Failure {
        at: None,
        message: "the program has no function `main`".to_owned(),
    })?;
    main.call::<()>(()).map_err(|error| failure(&error))?;
    drop((main, interpreter));
    Ok((model.take().finish()?, warnings))
}

/// The error of a program, at the line of the project's own code.
fn failure(name: &str, error: &Error, program: &Injected) -> Failure {
    let mut at = own_line(error.call_stack()).or_else(|| error.location().cloned());
    // Only the main program was changed, not the modules it imports.
    if let Some(at) = at.as_mut().filter(|at| at.file == name) {
        at.column = at.column.map(|column| program.column(at.line, column));
    }
    let message = match (error.kind(), error.exit_code()) {
        (ErrorKind::Exit, Some(code)) if error.message().is_empty() => {
            format!("the program ended itself with exit({code})")
        }
        _ => error.message().to_owned(),
    };
    Failure { at, message }
}

/// Runs an `Outil.um` and gives the model it describes, with the warnings of
/// Umka's compiler.
///
/// The program runs in the folder of its file, and **that is the folder of the
/// whole process meanwhile**: no other thread may use a relative path until
/// this returns. The `outil` command reads its file before it starts a thread;
/// [`load`](crate::load) reads one file at a time.
///
/// # Errors
///
/// The program does not compile or fails, or what it describes is not valid;
/// the message names the file and the line.
pub fn read_program(path: &Path, text: &str) -> Result<(File, Vec<String>), String> {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("{}: not the path of a file", path.display()))?;
    let _folder =
        Folder::enter(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let program = inject(text.strip_prefix('\u{feff}').unwrap_or(text));
    let place = |file: &str| folder.join(file).display().to_string();
    match describe(name, &program) {
        Ok((file, warnings)) => Ok((file, warnings)),
        Err(Failure { at: None, message }) => Err(format!("{}: {message}", path.display())),
        Err(Failure {
            at: Some(at),
            message,
        }) => {
            let column = at
                .column
                .map_or(String::new(), |column| format!(":{column}"));
            Err(format!(
                "{}:{}{column}: {message}",
                place(&at.file),
                at.line
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn injected(text: &str) -> String {
        inject(text).source
    }

    #[test]
    fn joins_the_import_clause_there_is() {
        let cases = [
            ("fn main() {}", "import \"outil.um\"; fn main() {}"),
            (
                "// a comment\n/* import \"x.um\"\n */ fn main() {}",
                "// a comment\n/* import \"x.um\"\n */ import \"outil.um\"; fn main() {}",
            ),
            (
                "import \"std.um\"\nfn main() {}",
                "import (\"outil.um\"; \"std.um\")\nfn main() {}",
            ),
            (
                "import s = \"std.um\" // the library\n",
                "import (\"outil.um\"; s = \"std.um\") // the library\n",
            ),
            (
                "import (\n    \"std.um\"\n    m = \"a)b.um\" // )\n)\n",
                "import (\"outil.um\"; \n    \"std.um\"\n    m = \"a)b.um\" // )\n)\n",
            ),
            ("import ()\n", "import (\"outil.um\"; )\n"),
            // A name that only starts like the word.
            ("important := 1\n", "import \"outil.um\"; important := 1\n"),
            ("", "import \"outil.um\"; "),
        ];
        for (text, expected) in cases {
            assert_eq!(injected(text), expected);
            assert_eq!(
                injected(text).matches('\n').count(),
                text.matches('\n').count()
            );
        }
    }

    #[test]
    fn gives_back_the_columns_as_written() {
        let text = "/* é */ import \"std.um\"; fn main() {}\n";
        let program = inject(text);
        let column = |text: &str, part: &str| {
            u32::try_from(text[..text.find(part).unwrap()].chars().count() + 1).unwrap()
        };
        for part in ["\"std.um\"", "; fn", "main"] {
            let umka = column(&program.source, part);
            assert_eq!(program.column(1, umka), column(text, part), "{part}");
        }
        assert_eq!(program.column(2, 5), 5);
    }

    #[test]
    fn leaves_a_program_it_cannot_help() {
        for text in [
            "import \"outil.um\"\nfn main() {}",
            "import (\"std.um\"; \"outil.um\")\n",
            "import \"std.um\nfn main() {}",
            "import (\"std.um\"\n",
            "import",
            "/* never closed",
        ] {
            let result = injected(text);
            assert!(
                result == text || result == format!("{text}import \"outil.um\"; "),
                "{result}"
            );
        }
    }
}
