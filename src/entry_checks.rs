use std::collections::HashMap;
use std::io::ErrorKind;

use thiserror::Error;

use crate::excuse_entry::Entry;
use crate::excuse_hasher::{self, LineSet};
use crate::paths;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EntryProblem {
    OutsideRoot { entry: usize },
    MissingFile { entry: usize },
    NotAFile { entry: usize },
    PastEndOfFile { entry: usize, file_lines: u32 },
    Stale { entry: usize },
    Overlap { first: usize, second: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntryChecks {
    pub(crate) paths: Vec<String>,
    pub(crate) problems: Vec<EntryProblem>,
    pub(crate) sound: Vec<usize>,
}

#[derive(Error, Debug)]
pub enum EntryCheckError {
    #[error("cannot read {path}")]
    Unreadable {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

pub(crate) enum Source {
    Missing,
    NotAFile,
    Lines(LineSet),
}

pub(crate) fn check_entries(root: &str, entries: &[Entry]) -> Result<EntryChecks, EntryCheckError> {
    check_entries_with_sources(root, entries).map(|(checks, _)| checks)
}

pub(crate) fn check_entries_with_sources(
    root: &str,
    entries: &[Entry],
) -> Result<(EntryChecks, HashMap<String, Source>), EntryCheckError> {
    let paths: Vec<String> = entries
        .iter()
        .map(|entry| paths::resolve(root, entry.path()))
        .collect();

    let mut sources: HashMap<String, Source> = HashMap::new();
    let mut own_problems: Vec<Option<EntryProblem>> = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let problem = match entry_state(root, &paths[index], entry, &mut sources)? {
            EntryState::Sound(_) => None,
            EntryState::OutsideRoot => Some(EntryProblem::OutsideRoot { entry: index }),
            EntryState::NotAFile => Some(EntryProblem::NotAFile { entry: index }),
            EntryState::MissingFile => Some(EntryProblem::MissingFile { entry: index }),
            EntryState::PastEndOfFile { file_lines } => Some(EntryProblem::PastEndOfFile {
                entry: index,
                file_lines,
            }),
            EntryState::Stale(_) => Some(EntryProblem::Stale { entry: index }),
        };
        own_problems.push(problem);
    }

    let sound = own_problems
        .iter()
        .enumerate()
        .filter(|(_, problem)| problem.is_none())
        .map(|(index, _)| index)
        .collect();

    let mut overlaps = find_overlaps(&paths, entries).into_iter().peekable();
    let mut problems = Vec::new();
    for (index, own) in own_problems.into_iter().enumerate() {
        problems.extend(own);
        while let Some((first, second)) = overlaps.next_if(|&(first, _)| first == index) {
            problems.push(EntryProblem::Overlap { first, second });
        }
    }

    let checks = EntryChecks {
        paths,
        problems,
        sound,
    };
    Ok((checks, sources))
}

pub(crate) enum EntryState<'a> {
    Sound(&'a LineSet),
    OutsideRoot,
    NotAFile,
    MissingFile,
    PastEndOfFile { file_lines: u32 },
    Stale(&'a LineSet),
}

pub(crate) fn entry_state<'a>(
    root: &str,
    path: &str,
    entry: &Entry,
    sources: &'a mut HashMap<String, Source>,
) -> Result<EntryState<'a>, EntryCheckError> {
    if !paths::is_inside(root, path) {
        return Ok(EntryState::OutsideRoot);
    }
    if path.ends_with('/') {
        return Ok(EntryState::NotAFile);
    }
    if !sources.contains_key(path) {
        sources.insert(path.to_string(), read_source(path)?);
    }
    Ok(match &sources[path] {
        Source::Missing => EntryState::MissingFile,
        Source::NotAFile => EntryState::NotAFile,
        Source::Lines(lines) => {
            let file_lines = lines.line_count();
            if entry.range().1 > file_lines {
                EntryState::PastEndOfFile { file_lines }
            } else {
                match lines.hash_range(entry.range()) {
                    Ok(hash) if hash == entry.hash() => EntryState::Sound(lines),
                    _ => EntryState::Stale(lines),
                }
            }
        }
    })
}

pub(crate) fn read_source(path: &str) -> Result<Source, EntryCheckError> {
    let unreadable = |source| EntryCheckError::Unreadable {
        path: path.to_string(),
        source,
    };
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => {
            let bytes = std::fs::read(path).map_err(unreadable)?;
            Ok(Source::Lines(excuse_hasher::from_bytes(&bytes)))
        }
        Ok(_) => Ok(Source::NotAFile),
        Err(err) if matches!(err.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(Source::Missing)
        }
        Err(err) => Err(unreadable(err)),
    }
}

fn find_overlaps(paths: &[String], entries: &[Entry]) -> Vec<(usize, usize)> {
    let mut by_path: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, path) in paths.iter().enumerate() {
        by_path.entry(path).or_default().push(index);
    }

    let mut overlaps = Vec::new();
    for mut group in by_path.into_values() {
        group.sort_by_key(|&index| entries[index].range().0);
        for (position, &first) in group.iter().enumerate() {
            let end = entries[first].range().1;
            for &second in &group[position + 1..] {
                if entries[second].range().0 > end {
                    break;
                }
                overlaps.push((first.min(second), first.max(second)));
            }
        }
    }
    overlaps.sort_unstable();
    overlaps
}

#[cfg(test)]
mod tests;
