// SPDX-FileCopyrightText: 2026 Progmasoft <support@progmasoft.com>
// SPDX-FileCopyrightText: 2026 Canonique <contact@canonique.co>
// SPDX-License-Identifier: EPL-2.0

//! Outil: build automation. A project describes its tasks in `Outil.json5`,
//! `Outil.yml` or `Outil.um`; Outil reads that file and runs the tasks.

// One switch of rUmka is unsafe; see `um::with_native_modules`.
#![deny(unsafe_code)]

pub mod model;
pub mod options;
pub mod run;
pub mod template;
pub mod um;
pub mod value;
pub mod yaml;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use model::File;
use options::Options;
use run::{Context, RunError};

/// The name of the JSON5 file.
pub const JSON5_FILE: &str = "Outil.json5";
/// The name of the YAML file.
pub const YAML_FILE: &str = "Outil.yml";

/// The name of the Umka program.
pub const UMKA_FILE: &str = "Outil.um";
/// The names of an Outil file, in the order Outil looks for them.
pub const FILES: [&str; 3] = [JSON5_FILE, YAML_FILE, UMKA_FILE];

/// Finds the Outil file of a directory or of the nearest directory above it.
///
/// # Errors
///
/// No file, or more than one in a directory.
pub fn find_file(start: &Path) -> Result<PathBuf, String> {
    for dir in start.ancestors() {
        let found: Vec<&str> = FILES
            .into_iter()
            .filter(|name| dir.join(name).is_file())
            .collect();
        match found.as_slice() {
            [] => {}
            [name] => return Ok(dir.join(name)),
            several => {
                return Err(format!(
                    "{} holds {}; a directory holds one Outil file",
                    dir.display(),
                    several.join(" and ")
                ));
            }
        }
    }
    Err(format!(
        "no {JSON5_FILE}, {YAML_FILE} or {UMKA_FILE} in {} or above it",
        start.display()
    ))
}

/// An Outil file, read.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    /// What it describes.
    pub file: File,
    /// What Umka's compiler warns of in an `Outil.um`.
    pub warnings: Vec<String>,
}

/// Reads and checks an Outil file. An `Outil.um` is a program, and reading it
/// runs it; see [`um`].
///
/// # Errors
///
/// The file cannot be read, is not JSON5, YAML or a program that runs, or is
/// not a valid Outil file.
pub fn load(path: &Path) -> Result<Loaded, String> {
    // An Outil.um changes the folder of the process while it is read.
    static READING: Mutex<()> = Mutex::new(());
    let _reading = READING.lock().unwrap_or_else(PoisonError::into_inner);
    let named = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let text = std::fs::read_to_string(path).map_err(|error| named(&error))?;
    let is = |name: &str| path.file_name().is_some_and(|file| file == name);
    if is(UMKA_FILE) {
        let (file, warnings) = um::read_program(path, &text)?;
        return Ok(Loaded { file, warnings });
    }
    let value = if is(YAML_FILE) {
        yaml::parse_yaml(&text)
    } else {
        value::parse_json5(&text)
    }
    .map_err(|error| named(&error))?;
    let file = model::read_file(&value).map_err(|error| named(&error))?;
    Ok(Loaded {
        file,
        warnings: Vec::new(),
    })
}

/// The tasks `--list` shows: those with a `desc` that are not internal.
#[must_use]
pub fn listing(file: &File) -> String {
    let shown: Vec<_> = file
        .tasks
        .iter()
        .filter(|(_, task)| task.desc.is_some() && !task.internal)
        .collect();
    let width = shown.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    let mut text = String::new();
    for (name, task) in shown {
        let desc = task.desc.as_deref().unwrap_or_default();
        // Writing to a String cannot fail.
        let _ = writeln!(text, "* {name:width$}  {desc}");
    }
    text
}

/// Runs tasks of a file in order; none runs `default`.
///
/// # Errors
///
/// An internal task named, or the first task that fails.
pub fn run_tasks(
    file: &File,
    path: PathBuf,
    tasks: &[String],
    options: &Options,
    working_dir: PathBuf,
) -> Result<(), RunError> {
    let mut tasks = tasks.to_vec();
    if tasks.is_empty() {
        tasks.push("default".to_owned());
    }
    for name in &tasks {
        let internal = file.task(name).is_some_and(|(_, task)| task.internal);
        if internal {
            return Err(RunError::Invalid(format!(
                "task `{name}` is internal; it cannot be called from the command line"
            )));
        }
    }
    let context = Context {
        file,
        path,
        options,
        working_dir,
    };
    for name in &tasks {
        run::run_task(&context, name, &[], &[], false)?;
    }
    Ok(())
}
