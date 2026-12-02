use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::atomic_write::write_if_changed;
use crate::error::Error;

pub fn post(dir: &str, message: &str) -> Result<(), Error> {
    match fs::create_dir(dir) {
        Err(source) if source.kind() != io::ErrorKind::AlreadyExists => {
            return Err(unusable(dir, source));
        }
        _ => {}
    }
    let path = format!("{dir}/{}", message_name());
    write_if_changed(&path, message.as_bytes())
        .map_err(|error| unusable(&error.path, error.source))?;
    Ok(())
}

pub fn take(dir: &str) -> Result<Vec<String>, Error> {
    let paths = message_paths(dir)?;
    let mut messages = Vec::with_capacity(paths.len());
    for path in &paths {
        let bytes = fs::read(path).map_err(|source| unusable(&path.to_string_lossy(), source))?;
        messages.push(String::from_utf8_lossy(&bytes).into_owned());
    }
    for path in &paths {
        fs::remove_file(path).map_err(|source| unusable(&path.to_string_lossy(), source))?;
    }
    Ok(messages)
}

fn message_paths(dir: &str) -> Result<Vec<PathBuf>, Error> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(unusable(dir, source)),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| unusable(dir, source))?;
        if entry.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|source| unusable(&entry.path().to_string_lossy(), source))?;
        if file_type.is_file() {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}

// The time orders the messages, the sequence those of a process posted at the same
// time, and the process id keeps the names of concurrent processes apart.
fn message_name() -> String {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("{nanos:030}-{sequence:020}-{}", std::process::id())
}

fn unusable(path: &str, source: io::Error) -> Error {
    Error::HookStateUnusable {
        path: path.to_string(),
        source,
    }
}

#[cfg(test)]
mod tests;
