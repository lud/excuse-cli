use std::collections::HashMap;

use crate::check::{
    EntryRef, OtherEntry, Requested, load_document, make_entry_ref, parse_requested_ranges,
    write_document,
};
use crate::entry_checks::{Source, read_source};
use crate::error::Error;
use crate::excuse_document::CommentedEntry;
use crate::excuse_entry::Entry;
use crate::excuse_formatter::format_path;
use crate::exit_codes::Status;
use crate::paths;
use crate::rm::RangeNotFound;
use crate::warning::Warning;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RehashOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub target: RehashTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RehashTarget {
    Ranges(Vec<String>),
    In(String),
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RehashResponse {
    pub status: Status,
    pub excuse_file: String,
    pub rehashed: Vec<RehashedEntry>,
    pub unchanged: Vec<OtherEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RehashedEntry {
    #[serde(flatten)]
    pub entry: EntryRef,
    pub previous_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(untagged)]
pub enum RehashProblem {
    RangeNotFound(RangeNotFound),
    Entry(RehashEntryProblem),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RehashEntryProblem {
    OutsideRoot { entry: EntryRef },
    NotAFile { entry: EntryRef },
    MissingFile { entry: EntryRef },
    PastEndOfFile { entry: EntryRef, file_lines: u32 },
}

pub fn rehash(
    options: &RehashOptions,
    warn: &mut dyn FnMut(Warning),
) -> Result<RehashResponse, Error> {
    let cwd = options.cwd.as_str();
    let requested = parse_arguments(options)?;

    let (excuse_path, mut document) = load_document(cwd, options.exfile.as_deref(), warn)?;
    let root = paths::parent_dir(&excuse_path).to_string();

    let resolved: Vec<String> = document
        .entries
        .iter()
        .map(|commented| paths::resolve(&root, commented.entry.path()))
        .collect();

    let mut targeted: Vec<usize> = Vec::new();
    let mut slots: Vec<Slot> = Vec::new();
    match (&options.target, &requested) {
        (RehashTarget::Ranges(_), Some(requested)) => {
            for range in requested {
                let exact: Vec<usize> = (0..resolved.len())
                    .filter(|&index| {
                        resolved[index] == range.resolved
                            && document.entries[index].entry.range() == (range.start, range.end)
                    })
                    .collect();
                if exact.is_empty() {
                    slots.push(Slot::Missed(RehashProblem::RangeNotFound(not_found(
                        range,
                        &document.entries,
                        &resolved,
                    ))));
                }
                slots.extend(exact.iter().map(|&index| Slot::Entry(index)));
                targeted.extend(exact);
            }
        }
        (RehashTarget::In(path), _) => {
            let path = paths::resolve(cwd, path);
            targeted.extend((0..resolved.len()).filter(|&index| resolved[index] == path));
            slots.extend(targeted.iter().map(|&index| Slot::Entry(index)));
        }
        _ => {
            targeted.extend(0..resolved.len());
            slots.extend(targeted.iter().map(|&index| Slot::Entry(index)));
        }
    }

    let mut sources: HashMap<&str, Source> = HashMap::new();
    let mut hashes: HashMap<usize, String> = HashMap::new();
    let mut problems = Vec::new();
    for slot in slots {
        let index = match slot {
            Slot::Missed(problem) => {
                problems.push(problem);
                continue;
            }
            Slot::Entry(index) => index,
        };
        let path = resolved[index].as_str();
        let entry = &document.entries[index].entry;
        let entry_ref = absolute_entry_ref(&document.entries[index], path);
        let problem = if !paths::is_inside(&root, path) {
            Some(RehashEntryProblem::OutsideRoot { entry: entry_ref })
        } else if path.ends_with('/') {
            Some(RehashEntryProblem::NotAFile { entry: entry_ref })
        } else {
            if !sources.contains_key(path) {
                sources.insert(path, read_source(path)?);
            }
            match &sources[path] {
                Source::NotAFile => Some(RehashEntryProblem::NotAFile { entry: entry_ref }),
                Source::Missing => Some(RehashEntryProblem::MissingFile { entry: entry_ref }),
                Source::Lines(lines) => match lines.hash_range(entry.range()) {
                    Ok(hash) => {
                        hashes.insert(index, hash);
                        None
                    }
                    Err(_) => Some(RehashEntryProblem::PastEndOfFile {
                        entry: entry_ref,
                        file_lines: lines.line_count(),
                    }),
                },
            }
        };
        problems.extend(problem.map(RehashProblem::Entry));
    }
    if !problems.is_empty() {
        return Err(Error::RehashRefused {
            path: excuse_path,
            problems,
        });
    }

    let mut rehashed = Vec::new();
    let mut unchanged = Vec::new();
    for &index in &targeted {
        let new_hash = &hashes[&index];
        let commented = &mut document.entries[index];
        if commented.entry.hash() == new_hash {
            unchanged.push(OtherEntry {
                line: commented.line.unwrap_or_default(),
                range: format_path(
                    &paths::relative(cwd, &resolved[index]),
                    commented.entry.range(),
                ),
            });
            continue;
        }
        let previous_hash = commented.entry.hash().to_string();
        commented.entry = Entry::new(
            commented.entry.path(),
            commented.entry.range(),
            new_hash,
            commented.entry.reason(),
        )
        .expect("the entry was valid and the hash comes from the hasher");
        rehashed.push(RehashedEntry {
            entry: make_entry_ref(cwd, commented, &resolved[index]),
            previous_hash,
        });
    }

    if !rehashed.is_empty() {
        write_document(&excuse_path, &document)?;
    }

    Ok(RehashResponse {
        status: Status::Ok,
        excuse_file: paths::relative(cwd, &excuse_path),
        rehashed,
        unchanged,
    })
}

enum Slot {
    Missed(RehashProblem),
    Entry(usize),
}

fn parse_arguments(options: &RehashOptions) -> Result<Option<Vec<Requested>>, Error> {
    let RehashTarget::Ranges(ranges) = &options.target else {
        return Ok(None);
    };
    let mut requested: Vec<Requested> = Vec::new();
    for range in parse_requested_ranges(&options.cwd, ranges)? {
        let known = requested.iter().any(|other| {
            other.resolved == range.resolved && other.start == range.start && other.end == range.end
        });
        if !known {
            requested.push(range);
        }
    }
    Ok(Some(requested))
}

fn absolute_entry_ref(commented: &CommentedEntry, resolved: &str) -> EntryRef {
    let (start, end) = commented.entry.range();
    EntryRef {
        line: commented.line.unwrap_or_default(),
        range: format_path(resolved, (start, end)),
        path: resolved.to_string(),
        start,
        end,
        hash: commented.entry.hash().to_string(),
        reason: commented.entry.reason().to_string(),
    }
}

fn not_found(range: &Requested, entries: &[CommentedEntry], resolved: &[String]) -> RangeNotFound {
    let text = format_path(&range.resolved, (range.start, range.end));
    let overlapping: Vec<OtherEntry> = entries
        .iter()
        .enumerate()
        .filter(|(index, commented)| {
            let (start, end) = commented.entry.range();
            resolved[*index] == range.resolved && range.start <= end && start <= range.end
        })
        .map(|(index, commented)| OtherEntry {
            line: commented.line.unwrap_or_default(),
            range: format_path(&resolved[index], commented.entry.range()),
        })
        .collect();
    let path = range.resolved.clone();
    if overlapping.is_empty() {
        RangeNotFound::NotFound {
            range: text,
            path,
            start: range.start,
            end: range.end,
        }
    } else {
        RangeNotFound::Overlap {
            range: text,
            path,
            start: range.start,
            end: range.end,
            entries: overlapping,
        }
    }
}

#[cfg(test)]
mod tests;
