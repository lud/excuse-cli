use std::error::Error as _;

use crate::add::{AddProblem, AddProblemKind};
use crate::check::OtherEntry;
use crate::check_text::covered_ranges;
use crate::coverage_report::ReportError;
use crate::entry_checks::EntryCheckError;
use crate::error::Error;
use crate::excuse_document::DocumentError;
use crate::excuse_formatter::format_path;
use crate::excuse_parser::parse_raw_range;
use crate::explain::{pointers as pointers_block, problem_pointers};
use crate::move_entry::{FromProblem, MoveProblem};
use crate::paths::{self, DiscoveryError};
use crate::rehash::{RehashEntryProblem, RehashProblem};
use crate::rm::RangeNotFound;

pub fn render_error(error: &Error, cwd: &str) -> String {
    let mut message = error.to_string();
    if let Some(path) = error_path(error) {
        message = message.replacen(path, &paths::relative(cwd, path), 1);
    }
    let mut text = format!("error: {message}\n");

    if let Error::AddRefused { problems, .. } = error {
        for problem in problems {
            text.push_str(&format!("  {}\n", problem_text(problem, cwd)));
        }
    }

    if let Error::RmRefused { problems, .. } = error {
        for problem in problems {
            text.push_str(&format!("  {}\n", rm_problem_text(problem, cwd)));
        }
    }

    if let Error::RehashRefused { problems, .. } = error {
        for problem in problems {
            text.push_str(&format!("  {}\n", rehash_problem_text(problem, cwd)));
        }
    }

    if let Error::MoveRefused { problems, .. } = error {
        for problem in problems {
            text.push_str(&format!("  {}\n", move_problem_text(problem, cwd)));
        }
    }

    if let Error::ExcuseFileInvalid {
        source: source @ DocumentError::InvalidLines(lines),
        ..
    } = error
    {
        text.push_str(&format!("  caused by: {source}\n"));
        for line in lines {
            text.push_str(&format!("  {line}\n"));
        }
    } else {
        let mut cause = error.source();
        while let Some(source) = cause {
            text.push_str(&format!("  caused by: {source}\n"));
            cause = source.source();
        }
    }
    let pointers = match error {
        Error::AddRefused { problems, .. } => {
            problem_pointers("add", problems.iter().map(|problem| problem.kind.kind()))
        }
        Error::RmRefused { problems, .. } => {
            problem_pointers("rm", problems.iter().map(RangeNotFound::kind))
        }
        Error::RehashRefused { problems, .. } => {
            problem_pointers("rehash", problems.iter().map(RehashProblem::kind))
        }
        Error::MoveRefused { problems, .. } => {
            problem_pointers("move", problems.iter().map(MoveProblem::kind))
        }
        _ => vec![error.code().to_string()],
    };
    text.push_str(&pointers_block(&pointers));
    if let Error::CoverageCommandFailed {
        output: Some(output),
        ..
    }
    | Error::CoverageReportNotUpdated {
        output: Some(output),
        ..
    } = error
    {
        text.push_str(&format!(
            "\nEnd of the output of the coverage command:\n{output}\n"
        ));
    }
    text
}

fn error_path(error: &Error) -> Option<&str> {
    match error {
        Error::Discovery(DiscoveryError::NotFound { start }) => Some(start),
        Error::Discovery(DiscoveryError::NotAFile { path })
        | Error::Discovery(DiscoveryError::Unreadable { path, .. })
        | Error::ExcuseFileMissing { path }
        | Error::ExcuseFileUnreadable { path, .. }
        | Error::ExcuseFileInvalid { path, .. }
        | Error::ExcuseFileUnwritable { path, .. }
        | Error::ExcuseFileExists { path }
        | Error::AddRefused { path, .. }
        | Error::RmRefused { path, .. }
        | Error::RehashRefused { path, .. }
        | Error::MoveRefused { path, .. }
        | Error::Report(ReportError::NotFound { path })
        | Error::Report(ReportError::Unreadable { path, .. })
        | Error::Report(ReportError::Invalid { path, .. })
        | Error::Report(ReportError::Empty { path })
        | Error::Report(ReportError::SourceNotFound { path })
        | Error::Report(ReportError::SourceUnreadable { path, .. })
        | Error::Report(ReportError::LineZero { path })
        | Error::Source(EntryCheckError::Unreadable { path, .. })
        | Error::CoverageReportNotUpdated { path, .. }
        | Error::HookStateUnusable { path, .. } => Some(path),
        Error::Report(ReportError::NotConfigured { .. })
        | Error::CurrentDirUnavailable
        | Error::InvalidArguments { .. }
        | Error::CoverageCommandNotConfigured
        | Error::CoverageCommandFailed { .. }
        | Error::HookInputInvalid { .. }
        | Error::GitUnavailable { .. }
        | Error::GitBaselineUnusable { .. }
        | Error::NotAGitRepository => None,
    }
}

fn relative_range(range: &str, cwd: &str) -> String {
    let (path, start, end) =
        parse_raw_range(range).expect("the core writes ranges the parser reads back");
    format_path(&paths::relative(cwd, &path), (start, end))
}

fn rm_problem_text(problem: &RangeNotFound, cwd: &str) -> String {
    match problem {
        RangeNotFound::NotFound { range, .. } => no_entry_text(range, &[], cwd),
        RangeNotFound::Overlap { range, entries, .. } => no_entry_text(range, entries, cwd),
    }
}

fn no_entry_text(range: &str, overlapping: &[OtherEntry], cwd: &str) -> String {
    let mut text = format!("{}: no entry at this range", relative_range(range, cwd));
    if !overlapping.is_empty() {
        let noun = if overlapping.len() == 1 {
            "entry"
        } else {
            "entries"
        };
        let list: Vec<String> = overlapping
            .iter()
            .map(|entry| {
                format!(
                    "{} at line {}",
                    relative_range(&entry.range, cwd),
                    entry.line
                )
            })
            .collect();
        text.push_str(&format!(", overlaps the {noun} {}", list.join(", ")));
    }
    text
}

fn move_problem_text(problem: &MoveProblem, cwd: &str) -> String {
    match problem {
        MoveProblem::From(FromProblem::NotFound { range, entries, .. }) => {
            no_entry_text(range, entries, cwd)
        }
        MoveProblem::To(problem) => problem_text(problem, cwd),
    }
}

fn rehash_problem_text(problem: &RehashProblem, cwd: &str) -> String {
    let (entry, description) = match problem {
        RehashProblem::RangeNotFound(not_found) => return rm_problem_text(not_found, cwd),
        RehashProblem::Entry(RehashEntryProblem::OutsideRoot { entry }) => (
            entry,
            "outside the directory of the excuse file".to_string(),
        ),
        RehashProblem::Entry(RehashEntryProblem::NotAFile { entry }) => {
            (entry, "not a file".to_string())
        }
        RehashProblem::Entry(RehashEntryProblem::MissingFile { entry }) => {
            (entry, "no such file".to_string())
        }
        RehashProblem::Entry(RehashEntryProblem::PastEndOfFile { entry, file_lines }) => {
            let noun = if *file_lines == 1 { "line" } else { "lines" };
            (
                entry,
                format!("past the end of the file, which has {file_lines} {noun}"),
            )
        }
    };
    format!(
        "{} at line {}: {description}",
        relative_range(&entry.range, cwd),
        entry.line
    )
}

fn problem_text(problem: &AddProblem, cwd: &str) -> String {
    let range = relative_range(&problem.range, cwd);
    let description = match &problem.kind {
        AddProblemKind::OutsideRoot => "outside the directory of the excuse file".to_string(),
        AddProblemKind::NotAFile => "not a file".to_string(),
        AddProblemKind::MissingFile => "no such file".to_string(),
        AddProblemKind::PastEndOfFile { file_lines } => {
            let noun = if *file_lines == 1 { "line" } else { "lines" };
            format!("past the end of the file, which has {file_lines} {noun}")
        }
        AddProblemKind::Blank => "only blank lines".to_string(),
        AddProblemKind::Covered { covered } => {
            format!("covered lines: {}", covered_ranges(covered))
        }
        AddProblemKind::NothingToExcuse => "no uncovered line to excuse".to_string(),
        AddProblemKind::Overlap { other } => format!(
            "overlaps the entry {} at line {}",
            relative_range(&other.range, cwd),
            other.line
        ),
        AddProblemKind::OverlapInRequest { other } => format!(
            "overlaps {}, also in the request",
            relative_range(&other.range, cwd)
        ),
    };
    format!("{range}: {description}")
}

#[cfg(test)]
mod tests;
