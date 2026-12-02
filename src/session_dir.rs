use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};

use crate::error::Error;

pub fn session_dir(temp_dir: &str, uid: u32, session_id: &str) -> Result<String, Error> {
    let root = format!("{}/excuse-{uid}", temp_dir.trim_end_matches('/'));
    prepare_user_dir(&root, uid).map_err(|source| unusable(&root, source))?;
    let dir = format!("{root}/claude-code/{session_id}");
    fs::create_dir_all(&dir).map_err(|source| unusable(&dir, source))?;
    Ok(dir)
}

// The temporary directory is shared between users: whoever can write here can
// talk to the agent.
fn prepare_user_dir(path: &str, uid: u32) -> io::Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let metadata = fs::symlink_metadata(path)?;
    let refusal = if metadata.is_symlink() {
        "is a symlink"
    } else if !metadata.is_dir() {
        "is not a directory"
    } else if metadata.uid() != uid {
        "belongs to another user"
    } else if metadata.mode() & 0o022 != 0 {
        "can be written by other users"
    } else {
        return Ok(());
    };
    Err(io::Error::other(refusal))
}

fn unusable(path: &str, source: io::Error) -> Error {
    Error::HookStateUnusable {
        path: path.to_string(),
        source,
    }
}

#[cfg(test)]
mod tests;
