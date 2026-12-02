use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::{Command, Output};

use thiserror::Error;
use xxhash_rust::xxh3::xxh3_64;

use crate::error::Error;

#[derive(Error, Debug)]
pub enum GitError {
    #[error("{0}")]
    CannotStart(std::io::Error),
    #[error("{}", failed_message(subcommand, *exit_code, stderr))]
    Failed {
        subcommand: String,
        exit_code: Option<i32>,
        stderr: String,
    },
}

fn failed_message(subcommand: &str, exit_code: Option<i32>, stderr: &str) -> String {
    let stderr = stderr.trim_end_matches(['\n', '\r']);
    match exit_code {
        Some(code) => format!("git {subcommand} exited with code {code}: {stderr}"),
        None => format!("git {subcommand} was killed by a signal: {stderr}"),
    }
}

pub fn read_tree_state(cwd: &str, git: &str) -> Result<Option<String>, Error> {
    if !in_repository(cwd) {
        return Ok(None);
    }
    hash_tree(cwd, git)
        .map(Some)
        .map_err(|source| Error::GitUnavailable { source })
}

// Git translates its messages, so they cannot tell a missing repository apart.
fn in_repository(cwd: &str) -> bool {
    Path::new(cwd)
        .ancestors()
        .any(|dir| dir.join(".git").symlink_metadata().is_ok())
}

fn hash_tree(cwd: &str, git: &str) -> Result<String, GitError> {
    let toplevel = successful(run_git(cwd, git, &["rev-parse", "--show-toplevel"])?)?;
    let toplevel = toplevel.strip_suffix(b"\n").unwrap_or(&toplevel);
    let root = Path::new(OsStr::from_bytes(toplevel));

    let head = run_git(cwd, git, &["rev-parse", "--verify", "--quiet", "HEAD"])?;
    // Without a commit at HEAD, `--quiet` exits with 1 and prints nothing.
    let head = if head.output.status.code() == Some(1) {
        Vec::new()
    } else {
        successful(head)?
    };

    let status = successful(run_git(
        cwd,
        git,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?)?;

    let mut state = Vec::new();
    add_part(&mut state, &head);
    let mut fields = status.split(|&byte| byte == 0).filter(|f| !f.is_empty());
    while let Some(field) = fields.next() {
        add_part(&mut state, field);
        // A rename or a copy is followed by the path it comes from.
        if field
            .iter()
            .take(2)
            .any(|&code| matches!(code, b'R' | b'C'))
        {
            add_part(&mut state, fields.next().unwrap_or_default());
        }
        let path = root.join(OsStr::from_bytes(field.get(3..).unwrap_or_default()));
        if let Some(hash) = content_hash(&path) {
            add_part(&mut state, &hash.to_le_bytes());
        }
    }
    Ok(format!("{:016x}", xxh3_64(&state)))
}

// The length keeps the parts apart.
fn add_part(state: &mut Vec<u8>, part: &[u8]) {
    state.extend_from_slice(&(part.len() as u64).to_le_bytes());
    state.extend_from_slice(part);
}

fn content_hash(path: &Path) -> Option<u64> {
    // Reading a pipe or a device, reached through a symlink, may never end.
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    fs::read(path).ok().map(|content| xxh3_64(&content))
}

struct GitRun<'a> {
    subcommand: &'a str,
    output: Output,
}

fn run_git<'a>(cwd: &str, git: &str, args: &[&'a str]) -> Result<GitRun<'a>, GitError> {
    let output = Command::new(git)
        // The agent may run git at the same time.
        .arg("--no-optional-locks")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(GitError::CannotStart)?;
    Ok(GitRun {
        subcommand: args[0],
        output,
    })
}

fn successful(run: GitRun) -> Result<Vec<u8>, GitError> {
    if run.output.status.success() {
        Ok(run.output.stdout)
    } else {
        Err(GitError::Failed {
            subcommand: run.subcommand.to_string(),
            exit_code: run.output.status.code(),
            stderr: String::from_utf8_lossy(&run.output.stderr).into_owned(),
        })
    }
}

#[cfg(test)]
mod tests;
