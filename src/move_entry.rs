use crate::add::{AddProblem, AddProblemKind, is_readable_candidate, make_problem, own_problem};
use crate::check::{
    EntryRef, OtherEntry, Requested, load_document, make_entry_ref, parse_requested_ranges,
    write_document,
};
use crate::entry_checks::read_source;
use crate::error::Error;
use crate::excuse_document::CommentedEntry;
use crate::excuse_entry::Entry;
use crate::excuse_formatter::format_path;
use crate::exit_codes::Status;
use crate::explain::MoveKind;
use crate::paths;
use crate::range_match::{RangeMatch, match_range, other_entry};
use crate::warning::Warning;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MoveResponse {
    pub status: Status,
    pub excuse_file: String,
    pub moved: Vec<MovedEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MovedEntry {
    #[serde(flatten)]
    pub entry: EntryRef,
    pub previous_range: String,
    pub previous_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(untagged)]
pub enum MoveProblem {
    From(FromProblem),
    To(AddProblem),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FromProblem {
    NotFound {
        range: String,
        path: String,
        start: u32,
        end: u32,
        entries: Vec<OtherEntry>,
    },
}

impl MoveProblem {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::From(FromProblem::NotFound { .. }) => MoveKind::NotFound.into(),
            Self::To(problem) => problem.kind.kind().into(),
        }
    }
}

pub fn move_entry(
    options: &MoveOptions,
    warn: &mut dyn FnMut(Warning),
) -> Result<MoveResponse, Error> {
    let cwd = options.cwd.as_str();
    let requested = parse_requested_ranges(cwd, &[options.from.clone(), options.to.clone()])?;
    let (from, to) = (&requested[0], &requested[1]);

    let (excuse_path, mut document) = load_document(cwd, options.exfile.as_deref(), warn)?;
    let root = paths::parent_dir(&excuse_path).to_string();

    let resolved: Vec<String> = document
        .entries
        .iter()
        .map(|commented| paths::resolve(&root, commented.entry.path()))
        .collect();

    let mut problems = Vec::new();
    let moving = match match_range(from, &document.entries, &resolved) {
        RangeMatch::Found(exact) => exact,
        RangeMatch::Missing(overlapping) => {
            problems.push(MoveProblem::From(FromProblem::NotFound {
                range: format_path(&from.resolved, (from.start, from.end)),
                path: from.resolved.clone(),
                start: from.start,
                end: from.end,
                entries: overlapping
                    .iter()
                    .map(|&index| other_entry(&document.entries[index], &resolved[index]))
                    .collect(),
            }));
            Vec::new()
        }
    };

    let source = if is_readable_candidate(&root, &to.resolved) {
        Some(read_source(&to.resolved)?)
    } else {
        None
    };
    let hash = own_problem(&root, to, source.as_ref(), None)
        .map_err(|kind| problems.push(MoveProblem::To(make_problem(to, kind))))
        .ok();
    // Without the entries to move, those that stay are unknown.
    if !moving.is_empty() {
        problems.extend(
            overlapped(to, &document.entries, &resolved, &moving).map(|other| {
                let kind = AddProblemKind::Overlap { other };
                MoveProblem::To(make_problem(to, kind))
            }),
        );
    }
    if !problems.is_empty() {
        return Err(Error::MoveRefused {
            path: excuse_path,
            problems,
        });
    }
    let hash = hash.expect("a range without a problem has a hash");

    let mut moved = Vec::new();
    for index in moving {
        let commented = &mut document.entries[index];
        let previous = make_entry_ref(cwd, commented, &resolved[index]);
        let path = if resolved[index] == to.resolved {
            commented.entry.path().to_string()
        } else {
            paths::relative(&root, &to.resolved)
        };
        commented.entry = Entry::new(&path, (to.start, to.end), &hash, commented.entry.reason())
            .expect("the entry was valid and the target was checked");
        moved.push(MovedEntry {
            entry: make_entry_ref(cwd, commented, &to.resolved),
            previous_range: previous.range,
            previous_hash: previous.hash,
        });
    }

    write_document(&excuse_path, &document)?;

    Ok(MoveResponse {
        status: Status::Ok,
        excuse_file: paths::relative(cwd, &excuse_path),
        moved,
    })
}

// The entries that stay and share lines with the range.
fn overlapped<'a>(
    range: &'a Requested,
    entries: &'a [CommentedEntry],
    resolved: &'a [String],
    moving: &'a [usize],
) -> impl Iterator<Item = OtherEntry> + 'a {
    (0..entries.len())
        .filter(move |index| {
            let (start, end) = entries[*index].entry.range();
            !moving.contains(index)
                && resolved[*index] == range.resolved
                && range.start <= end
                && start <= range.end
        })
        .map(|index| other_entry(&entries[index], &resolved[index]))
}

#[cfg(test)]
mod tests;
