use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Error, Debug)]
#[error("cannot write {path}")]
pub struct WriteError {
    pub path: String,
    #[source]
    pub source: std::io::Error,
}

pub(crate) fn write_if_changed(path: &str, content: &[u8]) -> Result<bool, WriteError> {
    write_resolved(path, content).map_err(|source| WriteError {
        path: path.to_string(),
        source,
    })
}

fn write_resolved(path: &str, content: &[u8]) -> io::Result<bool> {
    let target = resolve(path)?;
    let permissions = match fs::read(&target) {
        Ok(existing) if existing == content => return Ok(false),
        Ok(_) => {
            let permissions = fs::metadata(&target)?.permissions();
            if permissions.readonly() {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            Some(permissions)
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };

    let temporary = temporary_path(&target);
    let file = fs::File::options()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result =
        fill_temporary(file, content, permissions).and_then(|()| fs::rename(&temporary, &target));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map(|()| true)
}

fn resolve(path: &str) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(resolved) => Ok(resolved),
        Err(err) if err.kind() == io::ErrorKind::NotFound => match fs::symlink_metadata(path) {
            Err(missing) if missing.kind() == io::ErrorKind::NotFound => Ok(PathBuf::from(path)),
            _ => Err(err),
        },
        Err(err) => Err(err),
    }
}

fn temporary_path(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    target.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

fn fill_temporary(
    mut file: fs::File,
    content: &[u8],
    permissions: Option<fs::Permissions>,
) -> io::Result<()> {
    file.write_all(content)?;
    if let Some(permissions) = permissions {
        file.set_permissions(permissions)?;
    }
    file.sync_all()
}

#[cfg(test)]
mod tests;
