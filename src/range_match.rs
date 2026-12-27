use crate::check::{OtherEntry, Requested, parse_requested_ranges};
use crate::error::Error;
use crate::excuse_document::CommentedEntry;
use crate::excuse_formatter::format_path;
use crate::paths;
use crate::rm::RangeNotFound;

pub(crate) enum RangeMatch {
    Found(Vec<usize>),
    Missing(Vec<usize>),
}

pub(crate) fn parse_unique_ranges(cwd: &str, ranges: &[String]) -> Result<Vec<Requested>, Error> {
    let mut requested: Vec<Requested> = Vec::new();
    for range in parse_requested_ranges(cwd, ranges)? {
        let known = requested.iter().any(|other| {
            other.resolved == range.resolved && other.start == range.start && other.end == range.end
        });
        if !known {
            requested.push(range);
        }
    }
    Ok(requested)
}

pub(crate) fn match_range(
    range: &Requested,
    entries: &[CommentedEntry],
    resolved: &[String],
) -> RangeMatch {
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
        RangeMatch::Missing(overlapping)
    } else {
        RangeMatch::Found(exact)
    }
}

pub(crate) fn range_not_found(
    range: &Requested,
    overlapping: &[usize],
    entries: &[CommentedEntry],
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
            .map(|&index| other_entry(&entries[index], &show(&resolved[index])))
            .collect(),
    }
}

pub(crate) fn other_entry(commented: &CommentedEntry, path: &str) -> OtherEntry {
    OtherEntry {
        line: commented.line.unwrap_or_default(),
        range: format_path(path, commented.entry.range()),
    }
}
