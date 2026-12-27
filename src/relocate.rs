use std::collections::{BTreeSet, HashMap};

use crate::check::{EntryRef, OtherEntry, load_document, make_entry_ref, write_document};
use crate::entry_checks::{self, EntryChecks, EntryProblem, Source};
use crate::error::Error;
use crate::excuse_document::{Document, parse_document};
use crate::excuse_entry::Entry;
use crate::excuse_formatter::format_path;
use crate::excuse_hasher;
use crate::exit_codes::Status;
use crate::explain::RelocateKind;
use crate::git_baseline::{Baseline, follow_range};
use crate::paths;
use crate::warning::Warning;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelocateOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub git_baseline: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RelocateResponse {
    pub status: Status,
    pub excuse_file: String,
    pub moved: Vec<MovedEntry>,
    pub unresolved: Vec<Unresolved>,
    #[serde(skip)]
    pub max_entry_problems_shown: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MovedEntry {
    #[serde(flatten)]
    pub entry: EntryRef,
    pub previous_range: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MatchRange {
    pub range: String,
    pub path: String,
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Unresolved {
    NoMatch {
        entry: EntryRef,
    },
    SeveralMatches {
        entry: EntryRef,
        matches: Vec<MatchRange>,
        match_count: u32,
    },
    Overlap {
        entry: EntryRef,
        #[serde(rename = "match")]
        target: MatchRange,
        entries: Vec<OtherEntry>,
    },
    RepeatedMatch {
        entry: EntryRef,
        #[serde(rename = "match")]
        target: MatchRange,
        entries: Vec<OtherEntry>,
    },
}

impl Unresolved {
    pub(crate) fn kind(&self) -> RelocateKind {
        match self {
            Self::NoMatch { .. } => RelocateKind::NoMatch,
            Self::SeveralMatches { .. } => RelocateKind::SeveralMatches,
            Self::Overlap { .. } => RelocateKind::Overlap,
            Self::RepeatedMatch { .. } => RelocateKind::RepeatedMatch,
        }
    }
}

const MAX_MATCHES_GIVEN: usize = 5;

enum Search {
    NoMatch,
    Several { starts: Vec<u32>, count: u32 },
    One(u32),
}

#[derive(Default)]
struct Found {
    starts: Vec<u32>,
    count: u32,
}

pub fn relocate(
    options: &RelocateOptions,
    warn: &mut dyn FnMut(Warning),
) -> Result<RelocateResponse, Error> {
    let cwd = options.cwd.as_str();
    let (excuse_path, mut document) = load_document(cwd, options.exfile.as_deref(), warn)?;
    let root = paths::parent_dir(&excuse_path).to_string();

    let entries: Vec<Entry> = document
        .entries
        .iter()
        .map(|commented| commented.entry.clone())
        .collect();
    let (checks, sources) = entry_checks::check_entries_with_sources(&root, &entries)?;

    let mut candidates: Vec<usize> = checks
        .problems
        .iter()
        .filter_map(|problem| match *problem {
            EntryProblem::Stale { entry } | EntryProblem::PastEndOfFile { entry, .. } => {
                Some(entry)
            }
            _ => None,
        })
        .collect();
    candidates.sort_unstable();
    candidates.dedup();

    let mut searches = search_blocks(&checks.paths, &entries, &candidates, &sources);

    let several: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|index| matches!(searches[index], Search::Several { .. }))
        .collect();
    let commit = options.git_baseline.as_deref();
    if (commit.is_some() || !several.is_empty())
        && let Some(baseline) = Baseline::open(&root, commit)?
        && let Some(then) = baseline_document(&baseline, &excuse_path)?
    {
        let followed = follow_identical(
            &baseline, &then, &root, &entries, &checks, &sources, &several,
        )?;
        for (index, start) in followed {
            searches.insert(index, Search::One(start));
        }
    }

    let mut by_path: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, path) in checks.paths.iter().enumerate() {
        by_path.entry(path).or_default().push(index);
    }
    let block_len = |index: usize| {
        let (start, end) = entries[index].range();
        end - start + 1
    };
    let target_of = |index: usize, start: u32| (start, start + block_len(index) - 1);
    let overlaps = |a: (u32, u32), b: (u32, u32)| a.0 <= b.1 && b.0 <= a.1;

    let mut targets: HashMap<usize, (u32, u32)> = HashMap::new();
    for &index in &candidates {
        if let Search::One(start) = searches[&index] {
            targets.insert(index, target_of(index, start));
        }
    }

    let mut repeated: HashMap<usize, Vec<usize>> = HashMap::new();
    for (&index, &target) in &targets {
        let mut others: Vec<usize> = by_path[checks.paths[index].as_str()]
            .iter()
            .copied()
            .filter(|other| {
                *other != index
                    && targets
                        .get(other)
                        .is_some_and(|other_target| overlaps(target, *other_target))
            })
            .collect();
        if !others.is_empty() {
            others.sort_unstable();
            repeated.insert(index, others);
        }
    }

    let mut moving: HashMap<usize, (u32, u32)> = targets
        .iter()
        .filter(|(index, _)| !repeated.contains_key(index))
        .map(|(&index, &target)| (index, target))
        .collect();
    let staying_at = |moving: &HashMap<usize, (u32, u32)>, index: usize, target: (u32, u32)| {
        by_path[checks.paths[index].as_str()]
            .iter()
            .copied()
            .filter(|other| {
                *other != index
                    && !moving.contains_key(other)
                    && overlaps(target, entries[*other].range())
            })
            .collect::<Vec<usize>>()
    };
    let mut blocked: HashMap<usize, (u32, u32)> = HashMap::new();
    loop {
        let refused: Vec<(usize, (u32, u32))> = moving
            .iter()
            .filter(|&(&index, &target)| !staying_at(&moving, index, target).is_empty())
            .map(|(&index, &target)| (index, target))
            .collect();
        if refused.is_empty() {
            break;
        }
        for (index, target) in refused {
            moving.remove(&index);
            blocked.insert(index, target);
        }
    }

    let file_lines: Vec<u32> = document
        .entries
        .iter()
        .map(|commented| commented.line.unwrap_or_default())
        .collect();
    let other_entry = |index: usize| OtherEntry {
        line: file_lines[index],
        range: format_path(
            &paths::relative(cwd, &checks.paths[index]),
            entries[index].range(),
        ),
    };
    let match_range = |index: usize, target: (u32, u32)| {
        let path = paths::relative(cwd, &checks.paths[index]);
        MatchRange {
            range: format_path(&path, target),
            path,
            start: target.0,
            end: target.1,
        }
    };

    let mut unresolved = Vec::new();
    for &index in &candidates {
        let entry = make_entry_ref(cwd, &document.entries[index], &checks.paths[index]);
        if moving.contains_key(&index) {
            continue;
        }
        unresolved.push(match &searches[&index] {
            Search::NoMatch => Unresolved::NoMatch { entry },
            Search::Several { starts, count } => Unresolved::SeveralMatches {
                entry,
                matches: starts
                    .iter()
                    .map(|&start| match_range(index, target_of(index, start)))
                    .collect(),
                match_count: *count,
            },
            Search::One(_) => {
                if let Some(others) = repeated.get(&index) {
                    Unresolved::RepeatedMatch {
                        entry,
                        target: match_range(index, targets[&index]),
                        entries: others.iter().map(|&other| other_entry(other)).collect(),
                    }
                } else {
                    let target = blocked[&index];
                    Unresolved::Overlap {
                        entry,
                        target: match_range(index, target),
                        entries: staying_at(&moving, index, target)
                            .into_iter()
                            .map(other_entry)
                            .collect(),
                    }
                }
            }
        });
    }

    let mut moved = Vec::new();
    let mut order: Vec<usize> = moving.keys().copied().collect();
    order.sort_unstable();
    for index in order {
        let previous_range = other_entry(index).range;
        let commented = &mut document.entries[index];
        commented.entry = Entry::new(
            commented.entry.path(),
            moving[&index],
            commented.entry.hash(),
            commented.entry.reason(),
        )
        .expect("the entry was valid and the target is a range of the file");
        moved.push(MovedEntry {
            entry: make_entry_ref(cwd, commented, &checks.paths[index]),
            previous_range,
        });
    }

    if !moved.is_empty() {
        write_document(&excuse_path, &document)?;
    }

    let status = if unresolved.is_empty() {
        Status::Ok
    } else {
        Status::ProblemsFound
    };
    Ok(RelocateResponse {
        status,
        excuse_file: paths::relative(cwd, &excuse_path),
        moved,
        unresolved,
        max_entry_problems_shown: document.frontmatter.config.max_entry_problems_shown,
    })
}

// An invalid excuse file tells no place, like a missing one.
fn baseline_document(baseline: &Baseline, excuse_path: &str) -> Result<Option<Document>, Error> {
    Ok(baseline
        .read(excuse_path)?
        .and_then(|bytes| parse_document(&bytes).ok()))
}

// The new start of each entry of `several` whose place is told by the baseline.
fn follow_identical(
    baseline: &Baseline,
    then: &Document,
    root: &str,
    entries: &[Entry],
    checks: &EntryChecks,
    sources: &HashMap<String, Source>,
    several: &[usize],
) -> Result<Vec<(usize, u32)>, Error> {
    let identity = |index: usize| {
        let entry = &entries[index];
        (checks.paths[index].as_str(), entry.hash(), entry.reason())
    };
    let mut stale_by_identity: HashMap<(&str, &str, &str), Vec<usize>> = HashMap::new();
    for &index in several {
        stale_by_identity
            .entry(identity(index))
            .or_default()
            .push(index);
    }

    let mut followed = Vec::new();
    for ((path, hash, reason), mut stale) in stale_by_identity {
        let (Some(bytes), Source::Lines(now)) = (baseline.read(path)?, &sources[path]) else {
            continue;
        };
        let before = excuse_hasher::from_bytes(&bytes);
        let mut places: BTreeSet<(u32, u32)> = then
            .entries
            .iter()
            .map(|commented| &commented.entry)
            .filter(|entry| {
                paths::resolve(root, entry.path()) == path
                    && entry.hash() == hash
                    && entry.reason() == reason
                    && before
                        .hash_range(entry.range())
                        .is_ok_and(|found| found == hash)
            })
            .filter_map(|entry| follow_range(&before, now, entry.range()))
            .collect();
        for &index in &checks.sound {
            if identity(index) == (path, hash, reason) {
                places.remove(&entries[index].range());
            }
        }
        if places.len() == stale.len() {
            stale.sort_by_key(|&index| entries[index].range());
            followed.extend(
                stale
                    .into_iter()
                    .zip(places.into_iter().map(|(start, _)| start)),
            );
        }
    }
    Ok(followed)
}

fn search_blocks(
    resolved: &[String],
    entries: &[Entry],
    candidates: &[usize],
    sources: &HashMap<String, Source>,
) -> HashMap<usize, Search> {
    let block_len = |index: usize| {
        let (start, end) = entries[index].range();
        end - start + 1
    };
    let mut wanted: HashMap<&str, HashMap<u32, HashMap<&str, Found>>> = HashMap::new();
    for &index in candidates {
        wanted
            .entry(resolved[index].as_str())
            .or_default()
            .entry(block_len(index))
            .or_default()
            .insert(entries[index].hash(), Found::default());
    }

    for (path, source) in sources {
        let (Source::Lines(lines), Some(blocks)) = (source, wanted.get_mut(path.as_str())) else {
            continue;
        };
        for (len, hashes) in blocks {
            for (position, hash) in lines.window_hashes(*len).enumerate() {
                if let Some(found) = hashes.get_mut(hash.as_str()) {
                    found.count += 1;
                    if found.starts.len() < MAX_MATCHES_GIVEN {
                        found
                            .starts
                            .push(u32::try_from(position + 1).unwrap_or(u32::MAX));
                    }
                }
            }
        }
    }

    candidates
        .iter()
        .map(|&index| {
            let found = &wanted[resolved[index].as_str()][&block_len(index)][entries[index].hash()];
            let search = match found.count {
                0 => Search::NoMatch,
                1 => Search::One(found.starts[0]),
                count => Search::Several {
                    starts: found.starts.clone(),
                    count,
                },
            };
            (index, search)
        })
        .collect()
}

#[cfg(test)]
mod tests;
