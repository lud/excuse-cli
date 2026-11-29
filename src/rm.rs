use crate::check::{
    EntryRef, OtherEntry, Requested, load_document, make_entry_ref, parse_requested_ranges,
    write_document,
};
use crate::error::Error;
use crate::excuse_formatter::format_path;
use crate::exit_codes::Status;
use crate::paths;
use crate::warning::Warning;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RmOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub ranges: Vec<String>,
    pub if_exists: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RmResponse {
    pub status: Status,
    pub excuse_file: String,
    pub removed: Vec<RemovedEntry>,
    pub skipped: Vec<RangeNotFound>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RemovedEntry {
    #[serde(flatten)]
    pub entry: EntryRef,
    pub comments: Vec<String>,
    pub comments_moved_to: Option<CommentsMovedTo>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommentsMovedTo {
    Entry {
        range: String,
        path: String,
        start: u32,
        end: u32,
    },
    EndOfFile,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RangeNotFound {
    NotFound {
        range: String,
        path: String,
        start: u32,
        end: u32,
    },
    Overlap {
        range: String,
        path: String,
        start: u32,
        end: u32,
        entries: Vec<OtherEntry>,
    },
}

enum Match {
    Found(Vec<usize>),
    Missing(Vec<usize>),
}

pub fn rm(options: &RmOptions, warn: &mut dyn FnMut(Warning)) -> Result<RmResponse, Error> {
    let requested = parse_arguments(options)?;
    let cwd = options.cwd.as_str();

    let (excuse_path, mut document) = load_document(cwd, options.exfile.as_deref(), warn)?;
    let root = paths::parent_dir(&excuse_path).to_string();

    let resolved: Vec<String> = document
        .entries
        .iter()
        .map(|commented| paths::resolve(&root, commented.entry.path()))
        .collect();

    let matches: Vec<Match> = requested
        .iter()
        .map(|range| match_range(range, &document.entries, &resolved))
        .collect();

    if !options.if_exists {
        let problems: Vec<RangeNotFound> = requested
            .iter()
            .zip(&matches)
            .filter_map(|(range, found)| match found {
                Match::Missing(overlapping) => Some(not_found(
                    range,
                    overlapping,
                    &document.entries,
                    &resolved,
                    None,
                )),
                Match::Found(_) => None,
            })
            .collect();
        if !problems.is_empty() {
            return Err(Error::RmRefused {
                path: excuse_path,
                problems,
            });
        }
    }

    let skipped: Vec<RangeNotFound> = requested
        .iter()
        .zip(&matches)
        .filter_map(|(range, found)| match found {
            Match::Missing(overlapping) => Some(not_found(
                range,
                overlapping,
                &document.entries,
                &resolved,
                Some(cwd),
            )),
            Match::Found(_) => None,
        })
        .collect();

    let removed_order: Vec<usize> = matches
        .iter()
        .flat_map(|found| match found {
            Match::Found(indexes) => indexes.clone(),
            Match::Missing(_) => Vec::new(),
        })
        .collect();

    let mut is_removed = vec![false; document.entries.len()];
    for index in &removed_order {
        is_removed[*index] = true;
    }

    let removed: Vec<RemovedEntry> = removed_order
        .iter()
        .map(|&index| {
            let commented = &document.entries[index];
            let comments_moved_to = if commented.comments.is_empty() {
                None
            } else {
                Some(
                    match (index + 1..is_removed.len()).find(|next| !is_removed[*next]) {
                        Some(next) => {
                            let target =
                                make_entry_ref(cwd, &document.entries[next], &resolved[next]);
                            CommentsMovedTo::Entry {
                                range: target.range,
                                path: target.path,
                                start: target.start,
                                end: target.end,
                            }
                        }
                        None => CommentsMovedTo::EndOfFile,
                    },
                )
            };
            RemovedEntry {
                entry: make_entry_ref(cwd, commented, &resolved[index]),
                comments: commented.comments.clone(),
                comments_moved_to,
            }
        })
        .collect();

    if !removed_order.is_empty() {
        let mut pending: Vec<String> = Vec::new();
        let mut kept = Vec::new();
        for (index, mut commented) in std::mem::take(&mut document.entries)
            .into_iter()
            .enumerate()
        {
            if is_removed[index] {
                pending.append(&mut commented.comments);
            } else {
                pending.append(&mut commented.comments);
                commented.comments = std::mem::take(&mut pending);
                kept.push(commented);
            }
        }
        pending.append(&mut document.trailing_comments);
        document.trailing_comments = pending;
        document.entries = kept;

        write_document(&excuse_path, &document)?;
    }

    Ok(RmResponse {
        status: Status::Ok,
        excuse_file: paths::relative(cwd, &excuse_path),
        removed,
        skipped,
    })
}

fn parse_arguments(options: &RmOptions) -> Result<Vec<Requested>, Error> {
    let mut requested: Vec<Requested> = Vec::new();
    for range in parse_requested_ranges(&options.cwd, &options.ranges)? {
        let known = requested.iter().any(|other| {
            other.resolved == range.resolved && other.start == range.start && other.end == range.end
        });
        if !known {
            requested.push(range);
        }
    }
    Ok(requested)
}

fn match_range(
    range: &Requested,
    entries: &[crate::excuse_document::CommentedEntry],
    resolved: &[String],
) -> Match {
    let mut exact = Vec::new();
    let mut overlapping = Vec::new();
    for (index, commented) in entries.iter().enumerate() {
        if resolved[index] != range.resolved {
            continue;
        }
        let (start, end) = commented.entry.range();
        if start == range.start && end == range.end {
            exact.push(index);
        }
        if range.start <= end && start <= range.end {
            overlapping.push(index);
        }
    }
    if exact.is_empty() {
        Match::Missing(overlapping)
    } else {
        Match::Found(exact)
    }
}

fn not_found(
    range: &Requested,
    overlapping: &[usize],
    entries: &[crate::excuse_document::CommentedEntry],
    resolved: &[String],
    relative_to: Option<&str>,
) -> RangeNotFound {
    let show = |path: &str| match relative_to {
        Some(cwd) => paths::relative(cwd, path),
        None => path.to_string(),
    };
    let path = show(&range.resolved);
    let text = format_path(&path, (range.start, range.end));
    if overlapping.is_empty() {
        return RangeNotFound::NotFound {
            range: text,
            path,
            start: range.start,
            end: range.end,
        };
    }
    RangeNotFound::Overlap {
        range: text,
        path,
        start: range.start,
        end: range.end,
        entries: overlapping
            .iter()
            .map(|&index| OtherEntry {
                line: entries[index].line.unwrap_or_default(),
                range: format_path(&show(&resolved[index]), entries[index].entry.range()),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests;
