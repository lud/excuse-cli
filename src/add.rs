use std::collections::HashMap;

use crate::check::{OtherEntry, Requested, load_document, parse_requested_ranges, write_document};
use crate::coverage_model::{Coverage, LineState};
use crate::coverage_report::load_coverage;
use crate::entry_checks::{Source, read_source};
use crate::error::Error;
use crate::excuse_document::CommentedEntry;
use crate::excuse_entry::Entry;
use crate::excuse_formatter::format_path;
use crate::excuse_parser::parse_raw_range;
use crate::exit_codes::Status;
use crate::explain::AddKind;
use crate::paths;
use crate::warning::Warning;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub ranges: Vec<String>,
    pub reason: String,
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AddResponse {
    pub status: Status,
    pub excuse_file: String,
    pub added: Vec<AddedEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AddedEntry {
    pub range: String,
    pub path: String,
    pub start: u32,
    pub end: u32,
    pub hash: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddProblem {
    pub range: String,
    pub path: String,
    pub start: u32,
    pub end: u32,
    pub kind: AddProblemKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddProblemKind {
    OutsideRoot,
    NotAFile,
    MissingFile,
    PastEndOfFile { file_lines: u32 },
    Blank,
    Covered { covered: Vec<u32> },
    NothingToExcuse,
    Overlap { other: OtherEntry },
    OverlapInRequest { other: OtherRange },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct OtherRange {
    pub range: String,
}

impl serde::Serialize for AddProblem {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("kind", <&str>::from(self.kind.kind()))?;
        map.serialize_entry("range", &self.range)?;
        map.serialize_entry("path", &self.path)?;
        map.serialize_entry("start", &self.start)?;
        map.serialize_entry("end", &self.end)?;
        match &self.kind {
            AddProblemKind::PastEndOfFile { file_lines } => {
                map.serialize_entry("file_lines", file_lines)?
            }
            AddProblemKind::Covered { covered } => map.serialize_entry("covered", covered)?,
            AddProblemKind::Overlap { other } => map.serialize_entry("other", other)?,
            AddProblemKind::OverlapInRequest { other } => map.serialize_entry("other", other)?,
            AddProblemKind::OutsideRoot
            | AddProblemKind::NotAFile
            | AddProblemKind::MissingFile
            | AddProblemKind::Blank
            | AddProblemKind::NothingToExcuse => {}
        }
        map.end()
    }
}

impl AddProblemKind {
    pub(crate) fn kind(&self) -> AddKind {
        match self {
            AddProblemKind::OutsideRoot => AddKind::OutsideRoot,
            AddProblemKind::NotAFile => AddKind::NotAFile,
            AddProblemKind::MissingFile => AddKind::MissingFile,
            AddProblemKind::PastEndOfFile { .. } => AddKind::PastEndOfFile,
            AddProblemKind::Blank => AddKind::Blank,
            AddProblemKind::Covered { .. } => AddKind::Covered,
            AddProblemKind::NothingToExcuse => AddKind::NothingToExcuse,
            AddProblemKind::Overlap { .. } => AddKind::Overlap,
            AddProblemKind::OverlapInRequest { .. } => AddKind::OverlapInRequest,
        }
    }
}

pub fn add(options: &AddOptions, warn: &mut dyn FnMut(Warning)) -> Result<AddResponse, Error> {
    let (requested, reason) = parse_arguments(options)?;
    let cwd = options.cwd.as_str();

    let (excuse_path, mut document) = load_document(cwd, options.exfile.as_deref(), warn)?;
    let root = paths::parent_dir(&excuse_path).to_string();

    let coverage = if options.force {
        None
    } else {
        Some(load_coverage(&root, &document.frontmatter.config)?)
    };

    let existing: Vec<(String, (u32, u32), Option<u32>)> = document
        .entries
        .iter()
        .map(|commented| {
            let entry = &commented.entry;
            (
                paths::resolve(&root, entry.path()),
                entry.range(),
                commented.line,
            )
        })
        .collect();

    let mut sources: HashMap<String, Source> = HashMap::new();
    let mut problems = Vec::new();
    let mut hashes = Vec::new();
    for (index, range) in requested.iter().enumerate() {
        if !sources.contains_key(&range.resolved) && is_readable_candidate(&root, &range.resolved) {
            let source = read_source(&range.resolved)?;
            sources.insert(range.resolved.clone(), source);
        }
        let source = sources.get(&range.resolved);

        let make = |kind| make_problem(range, kind);
        match own_problem(&root, range, source, coverage.as_ref()) {
            Ok(hash) => hashes.push(hash),
            Err(kind) => problems.push(make(kind)),
        }
        for (path, (start, end), line) in &existing {
            if *path == range.resolved && range.start <= *end && *start <= range.end {
                problems.push(make(AddProblemKind::Overlap {
                    other: OtherEntry {
                        line: line.unwrap_or_default(),
                        range: format_path(path, (*start, *end)),
                    },
                }));
            }
        }
        for later in &requested[index + 1..] {
            if later.resolved == range.resolved
                && range.start <= later.end
                && later.start <= range.end
            {
                problems.push(make(AddProblemKind::OverlapInRequest {
                    other: OtherRange {
                        range: format_path(&later.resolved, (later.start, later.end)),
                    },
                }));
            }
        }
    }
    if !problems.is_empty() {
        return Err(Error::AddRefused {
            path: excuse_path,
            problems,
        });
    }

    let mut added = Vec::new();
    for (range, hash) in requested.iter().zip(hashes) {
        let relative_to_root = paths::relative(&root, &range.resolved);
        let entry = Entry::new(&relative_to_root, (range.start, range.end), &hash, &reason)
            .expect("the arguments were checked");
        let relative_to_cwd = paths::relative(cwd, &range.resolved);
        added.push(AddedEntry {
            range: format_path(&relative_to_cwd, (range.start, range.end)),
            path: relative_to_cwd,
            start: range.start,
            end: range.end,
            hash,
            reason: entry.reason().to_string(),
        });
        document.entries.push(CommentedEntry {
            line: None,
            comments: Vec::new(),
            entry,
        });
    }

    write_document(&excuse_path, &document)?;

    Ok(AddResponse {
        status: Status::Ok,
        excuse_file: paths::relative(cwd, &excuse_path),
        added,
    })
}

fn parse_arguments(options: &AddOptions) -> Result<(Vec<Requested>, String), Error> {
    let invalid = |message: String| Error::InvalidArguments { message };

    if parse_raw_range(&options.reason).is_ok() {
        return Err(invalid(format!(
            "the reason is missing: the last argument `{}` is a range",
            options.reason
        )));
    }
    let requested = parse_requested_ranges(&options.cwd, &options.ranges)?;
    if options.reason.trim().is_empty() {
        return Err(invalid("the reason is empty".to_string()));
    }
    Ok((requested, options.reason.clone()))
}

pub(crate) fn is_readable_candidate(root: &str, path: &str) -> bool {
    paths::is_inside(root, path) && !path.ends_with('/')
}

pub(crate) fn make_problem(range: &Requested, kind: AddProblemKind) -> AddProblem {
    AddProblem {
        range: format_path(&range.resolved, (range.start, range.end)),
        path: range.resolved.clone(),
        start: range.start,
        end: range.end,
        kind,
    }
}

pub(crate) fn own_problem(
    root: &str,
    range: &Requested,
    source: Option<&Source>,
    coverage: Option<&Coverage>,
) -> Result<String, AddProblemKind> {
    if !paths::is_inside(root, &range.resolved) {
        return Err(AddProblemKind::OutsideRoot);
    }
    let lines = match source {
        None | Some(Source::NotAFile) => return Err(AddProblemKind::NotAFile),
        Some(Source::Missing) => return Err(AddProblemKind::MissingFile),
        Some(Source::Lines(lines)) => lines,
    };
    let file_lines = lines.line_count();
    if range.end > file_lines {
        return Err(AddProblemKind::PastEndOfFile { file_lines });
    }
    if lines.is_blank_range((range.start, range.end)) {
        return Err(AddProblemKind::Blank);
    }
    if let Some(coverage) = coverage {
        coverage_problem(coverage, range)?;
    }
    Ok(lines
        .hash_range((range.start, range.end))
        .expect("the range was checked against the file"))
}

fn coverage_problem(coverage: &Coverage, range: &Requested) -> Result<(), AddProblemKind> {
    let states: Vec<(u32, LineState)> = (range.start..=range.end)
        .map(|line| (line, coverage.line_state(&range.resolved, line)))
        .collect();
    let covered: Vec<u32> = states
        .iter()
        .filter(|(_, state)| *state == LineState::Covered)
        .map(|(line, _)| *line)
        .collect();
    if !covered.is_empty() {
        return Err(AddProblemKind::Covered { covered });
    }
    if states
        .iter()
        .all(|(_, state)| *state != LineState::Uncovered)
    {
        return Err(AddProblemKind::NothingToExcuse);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
