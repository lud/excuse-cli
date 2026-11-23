use std::error::Error as _;

use crate::add::{AddProblem, AddProblemKind};
use crate::check_text::covered_ranges;
use crate::coverage_report::ReportError;
use crate::entry_checks::EntryCheckError;
use crate::error::Error;
use crate::excuse_document::DocumentError;
use crate::excuse_formatter::format_path;
use crate::excuse_parser::parse_raw_block_ref;
use crate::paths::{self, DiscoveryError};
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
        | Error::AddRefused { path, .. }
        | Error::RmRefused { path, .. }
        | Error::Report(ReportError::NotFound { path })
        | Error::Report(ReportError::Unreadable { path, .. })
        | Error::Report(ReportError::Invalid { path, .. })
        | Error::Report(ReportError::Empty { path })
        | Error::Report(ReportError::SourceNotFound { path })
        | Error::Report(ReportError::SourceUnreadable { path, .. })
        | Error::Report(ReportError::LineZero { path })
        | Error::Source(EntryCheckError::Unreadable { path, .. }) => Some(path),
        Error::Report(ReportError::NotConfigured { .. })
        | Error::Report(ReportError::UnsupportedFormat { .. })
        | Error::CurrentDirUnavailable
        | Error::InvalidArguments { .. } => None,
    }
}

fn relative_range(range: &str, cwd: &str) -> String {
    let (path, start, end) =
        parse_raw_block_ref(range).expect("the core writes ranges the parser reads back");
    format_path(&paths::relative(cwd, &path), (start, end))
}

fn rm_problem_text(problem: &RangeNotFound, cwd: &str) -> String {
    match problem {
        RangeNotFound::NotFound { range, .. } => {
            format!("{}: no entry at this range", relative_range(range, cwd))
        }
        RangeNotFound::Overlap { range, entries, .. } => {
            let noun = if entries.len() == 1 {
                "entry"
            } else {
                "entries"
            };
            let list: Vec<String> = entries
                .iter()
                .map(|entry| {
                    format!(
                        "{} at line {}",
                        relative_range(&entry.range, cwd),
                        entry.line
                    )
                })
                .collect();
            format!(
                "{}: no entry at this range, overlaps the {noun} {}",
                relative_range(range, cwd),
                list.join(", ")
            )
        }
    }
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
