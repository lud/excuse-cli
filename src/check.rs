use crate::atomic_write::write_if_changed;
use crate::coverage_command::run_coverage_command;
use crate::coverage_comparison::{self, CoverageProblem, ExcusedRange};
use crate::coverage_report::load_coverage;
use crate::entry_checks::{self, EntryProblem};
use crate::error::Error;
use crate::excuse_document::{CommentedEntry, Document, format_document, parse_document};
use crate::excuse_formatter::format_path;
use crate::excuse_parser::parse_raw_range;
use crate::exit_codes::Status;
use crate::explain::CheckKind;
use crate::paths;
use crate::warning::Warning;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Warning(Warning),
    CoverageCommandStarted { command: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub run_coverage: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CheckResponse {
    pub status: Status,
    pub excuse_file: String,
    pub report: String,
    pub lines: LineCounts,
    pub entry_problems: Vec<EntryProblemReport>,
    pub coverage_problems: Vec<CoverageProblemReport>,
    #[serde(skip)]
    pub max_entry_problems_shown: u32,
    #[serde(skip)]
    pub max_coverage_problems_shown: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LineCounts {
    pub covered: usize,
    pub excused: usize,
    pub unexcused: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct EntryRef {
    pub line: u32,
    pub range: String,
    pub path: String,
    pub start: u32,
    pub end: u32,
    pub hash: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct OtherEntry {
    pub line: u32,
    pub range: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EntryProblemReport {
    OutsideRoot { entry: EntryRef },
    MissingFile { entry: EntryRef },
    NotAFile { entry: EntryRef },
    PastEndOfFile { entry: EntryRef, file_lines: u32 },
    Stale { entry: EntryRef },
    Overlap { entry: EntryRef, other: OtherEntry },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoverageProblemReport {
    Uncovered {
        range: String,
        path: String,
        start: u32,
        end: u32,
    },
    ExcusedCovered {
        entry: EntryRef,
        covered: Vec<u32>,
    },
    NothingToExcuse {
        entry: EntryRef,
    },
}

impl EntryProblemReport {
    pub(crate) fn kind(&self) -> CheckKind {
        match self {
            Self::OutsideRoot { .. } => CheckKind::OutsideRoot,
            Self::MissingFile { .. } => CheckKind::MissingFile,
            Self::NotAFile { .. } => CheckKind::NotAFile,
            Self::PastEndOfFile { .. } => CheckKind::PastEndOfFile,
            Self::Stale { .. } => CheckKind::Stale,
            Self::Overlap { .. } => CheckKind::Overlap,
        }
    }
}

impl CoverageProblemReport {
    pub(crate) fn kind(&self) -> CheckKind {
        match self {
            Self::Uncovered { .. } => CheckKind::Uncovered,
            Self::ExcusedCovered { .. } => CheckKind::ExcusedCovered,
            Self::NothingToExcuse { .. } => CheckKind::NothingToExcuse,
        }
    }
}

pub fn check(
    options: &CheckOptions,
    notify: &mut dyn FnMut(Notice),
) -> Result<CheckResponse, Error> {
    let (excuse_path, document) =
        load_document(&options.cwd, options.exfile.as_deref(), &mut |warning| {
            notify(Notice::Warning(warning))
        })?;
    let root = paths::parent_dir(&excuse_path).to_string();
    let cwd = options.cwd.as_str();

    let config = &document.frontmatter.config;
    if options.run_coverage {
        run_coverage_command(&root, config, notify)?;
    }
    let coverage = load_coverage(&root, config)?;
    let report_path = paths::resolve(&root, config.report.as_deref().unwrap_or_default());

    let entries: Vec<_> = document
        .entries
        .iter()
        .map(|commented| commented.entry.clone())
        .collect();
    let checks = entry_checks::check_entries(&root, &entries)?;

    let excused: Vec<ExcusedRange> = checks
        .sound
        .iter()
        .map(|&index| ExcusedRange {
            entry: index,
            path: checks.paths[index].clone(),
            range: entries[index].range(),
        })
        .collect();
    let comparison = coverage_comparison::compare(&coverage, &excused);

    let entry_ref =
        |index: usize| make_entry_ref(cwd, &document.entries[index], &checks.paths[index]);

    let entry_problems: Vec<EntryProblemReport> = checks
        .problems
        .iter()
        .map(|problem| match *problem {
            EntryProblem::OutsideRoot { entry } => EntryProblemReport::OutsideRoot {
                entry: entry_ref(entry),
            },
            EntryProblem::MissingFile { entry } => EntryProblemReport::MissingFile {
                entry: entry_ref(entry),
            },
            EntryProblem::NotAFile { entry } => EntryProblemReport::NotAFile {
                entry: entry_ref(entry),
            },
            EntryProblem::PastEndOfFile { entry, file_lines } => {
                EntryProblemReport::PastEndOfFile {
                    entry: entry_ref(entry),
                    file_lines,
                }
            }
            EntryProblem::Stale { entry } => EntryProblemReport::Stale {
                entry: entry_ref(entry),
            },
            EntryProblem::Overlap { first, second } => {
                let other = entry_ref(second);
                EntryProblemReport::Overlap {
                    entry: entry_ref(first),
                    other: OtherEntry {
                        line: other.line,
                        range: other.range,
                    },
                }
            }
        })
        .collect();

    let coverage_problems: Vec<CoverageProblemReport> = comparison
        .problems
        .iter()
        .map(|problem| match problem {
            CoverageProblem::Uncovered { path, range } => {
                let path = paths::relative(cwd, path);
                CoverageProblemReport::Uncovered {
                    range: format_path(&path, *range),
                    path,
                    start: range.0,
                    end: range.1,
                }
            }
            CoverageProblem::ExcusedCovered { entry, covered } => {
                CoverageProblemReport::ExcusedCovered {
                    entry: entry_ref(*entry),
                    covered: covered.clone(),
                }
            }
            CoverageProblem::NothingToExcuse { entry } => CoverageProblemReport::NothingToExcuse {
                entry: entry_ref(*entry),
            },
        })
        .collect();

    let status = if entry_problems.is_empty() && coverage_problems.is_empty() {
        Status::Ok
    } else {
        Status::ProblemsFound
    };

    Ok(CheckResponse {
        status,
        excuse_file: paths::relative(cwd, &excuse_path),
        report: paths::relative(cwd, &report_path),
        lines: LineCounts {
            covered: comparison.covered,
            excused: comparison.excused,
            unexcused: comparison.unexcused,
        },
        entry_problems,
        coverage_problems,
        max_entry_problems_shown: config.max_entry_problems_shown,
        max_coverage_problems_shown: config.max_coverage_problems_shown,
    })
}

pub(crate) fn load_document(
    cwd: &str,
    exfile: Option<&str>,
    warn: &mut dyn FnMut(Warning),
) -> Result<(String, Document), Error> {
    let excuse_path = match exfile {
        Some(exfile) => paths::resolve(cwd, exfile),
        None => paths::find_excuse_file(cwd)?,
    };

    let bytes = std::fs::read(&excuse_path).map_err(|source| {
        if source.kind() == std::io::ErrorKind::NotFound {
            Error::ExcuseFileMissing {
                path: excuse_path.clone(),
            }
        } else {
            Error::ExcuseFileUnreadable {
                path: excuse_path.clone(),
                source,
            }
        }
    })?;
    let document = parse_document(&bytes).map_err(|source| Error::ExcuseFileInvalid {
        path: excuse_path.clone(),
        source,
    })?;

    for key in &document.frontmatter.unknown_keys {
        warn(Warning::UnknownFrontmatterKey { key: key.clone() });
    }
    Ok((excuse_path, document))
}

pub(crate) struct Requested {
    pub(crate) resolved: String,
    pub(crate) start: u32,
    pub(crate) end: u32,
}

pub(crate) fn parse_requested_ranges(
    cwd: &str,
    ranges: &[String],
) -> Result<Vec<Requested>, Error> {
    let invalid = |message: String| Error::InvalidArguments { message };
    if ranges.is_empty() {
        return Err(invalid("at least one range is required".to_string()));
    }
    let mut requested = Vec::new();
    for raw in ranges {
        let (path, start, end) = parse_raw_range(raw)
            .map_err(|error| invalid(format!("invalid range `{raw}`: {error}")))?;
        requested.push(Requested {
            resolved: paths::resolve(cwd, &path),
            start,
            end,
        });
    }
    Ok(requested)
}

pub(crate) fn write_document(excuse_path: &str, document: &Document) -> Result<(), Error> {
    write_if_changed(excuse_path, format_document(document).as_bytes())
        .map(|_| ())
        .map_err(|error| Error::ExcuseFileUnwritable {
            path: excuse_path.to_string(),
            source: error.source,
        })
}

pub(crate) fn make_entry_ref(cwd: &str, commented: &CommentedEntry, resolved: &str) -> EntryRef {
    let entry = &commented.entry;
    let path = paths::relative(cwd, resolved);
    let (start, end) = entry.range();
    EntryRef {
        line: commented.line.unwrap_or_default(),
        range: format_path(&path, (start, end)),
        path,
        start,
        end,
        hash: entry.hash().to_string(),
        reason: entry.reason().to_string(),
    }
}

#[cfg(test)]
mod tests;
