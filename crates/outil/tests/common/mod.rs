// SPDX-FileCopyrightText: 2026 Progmasoft <support@progmasoft.com>
// SPDX-FileCopyrightText: 2026 Canonique <contact@canonique.co>
// SPDX-License-Identifier: EPL-2.0

//! Projects in directories of their own, for the tests of the command.

// Each test file uses a part of this.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A directory of one test, removed when the test ends.
pub struct Project {
    dir: PathBuf,
}

impl Project {
    pub fn new(json5: &str) -> Self {
        Self::with_file("Outil.json5", json5)
    }

    pub fn yaml(text: &str) -> Self {
        Self::with_file("Outil.yml", text)
    }

    pub fn with_file(name: &str, text: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        // Cargo's directory for the files of integration tests, inside target/.
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "outil-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
        Project { dir }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn run(&self, arguments: &[&str]) -> Output {
        run_in(&self.dir, arguments)
    }
}

/// Runs `outil` in a directory.
pub fn run_in(dir: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_outil"))
        .args(arguments)
        .current_dir(dir)
        .env_remove("OUTIL_TEST_FROM_ENV")
        .output()
        .unwrap()
}

impl Drop for Project {
    fn drop(&mut self) {
        // Only the directory this test made.
        if self.dir.starts_with(env!("CARGO_TARGET_TMPDIR")) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
