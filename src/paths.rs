use thiserror::Error;

pub(crate) const EXCUSE_FILE_NAME: &str = "test-excuses.txt";

#[derive(Error, Debug)]
pub enum DiscoveryError {
    #[error("no {EXCUSE_FILE_NAME} found in {start} or its parent directories")]
    NotFound { start: String },
    #[error("{path} is not a file")]
    NotAFile { path: String },
    #[error("cannot look for {path}")]
    Unreadable {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

fn segments(path: &str) -> impl Iterator<Item = &str> {
    path.split('/').filter(|segment| !segment.is_empty())
}

fn join(segments: &[&str], trailing_slash: bool) -> String {
    let mut joined = String::new();
    for segment in segments {
        joined.push('/');
        joined.push_str(segment);
    }
    if joined.is_empty() || trailing_slash {
        joined.push('/');
    }
    joined
}

pub(crate) fn resolve(base: &str, path: &str) -> String {
    let mut resolved: Vec<&str> = Vec::new();
    let start = if path.starts_with('/') { "" } else { base };
    for segment in segments(start).chain(segments(path)) {
        match segment {
            "." => {}
            ".." => {
                resolved.pop();
            }
            _ => resolved.push(segment),
        }
    }
    join(&resolved, path.ends_with('/'))
}

pub(crate) fn relative(from_dir: &str, path: &str) -> String {
    let from: Vec<&str> = segments(from_dir).collect();
    let target: Vec<&str> = segments(path).collect();
    let common = from.iter().zip(&target).take_while(|(a, b)| a == b).count();

    let mut parts: Vec<&str> = vec![".."; from.len() - common];
    parts.extend(&target[common..]);

    let trailing_slash = path.ends_with('/') && !target.is_empty();
    if parts.is_empty() {
        return if trailing_slash { "./" } else { "." }.to_string();
    }
    let mut written = parts.join("/");
    if trailing_slash {
        written.push('/');
    }
    written
}

pub(crate) fn is_inside(dir: &str, path: &str) -> bool {
    let dir: Vec<&str> = segments(dir).collect();
    let path: Vec<&str> = segments(path).collect();
    path.len() > dir.len() && path[..dir.len()] == dir[..]
}

pub(crate) fn parent_dir(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) | None => "/",
        Some(index) => &trimmed[..index],
    }
}

pub(crate) fn find_excuse_file(start_dir: &str) -> Result<String, DiscoveryError> {
    let mut dir = start_dir.trim_end_matches('/');
    loop {
        let candidate = format!("{dir}/{EXCUSE_FILE_NAME}");
        match inspect(&candidate)? {
            Candidate::File => return Ok(candidate),
            Candidate::NotAFile => return Err(DiscoveryError::NotAFile { path: candidate }),
            Candidate::Missing => {}
        }
        if dir.is_empty() {
            return Err(DiscoveryError::NotFound {
                start: start_dir.to_string(),
            });
        }
        dir = parent_dir(dir).trim_end_matches('/');
    }
}

enum Candidate {
    File,
    NotAFile,
    Missing,
}

fn inspect(candidate: &str) -> Result<Candidate, DiscoveryError> {
    let unreadable = |source| DiscoveryError::Unreadable {
        path: candidate.to_string(),
        source,
    };
    match std::fs::metadata(candidate) {
        Ok(metadata) if metadata.is_file() => Ok(Candidate::File),
        Ok(_) => Ok(Candidate::NotAFile),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            match std::fs::symlink_metadata(candidate) {
                Ok(_) => Ok(Candidate::NotAFile),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Candidate::Missing),
                Err(err) => Err(unreadable(err)),
            }
        }
        Err(err) => Err(unreadable(err)),
    }
}

#[cfg(test)]
mod tests;
