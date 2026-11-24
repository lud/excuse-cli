use thiserror::Error;

use crate::add::AddProblem;
use crate::coverage_report::ReportError;
use crate::entry_checks::EntryCheckError;
use crate::excuse_document::DocumentError;
use crate::paths::DiscoveryError;
use crate::rehash::RehashProblem;
use crate::rm::RangeNotFound;

#[derive(Error, Debug)]
pub enum Error {
    #[error(transparent)]
    Discovery(#[from] DiscoveryError),
    #[error("excuse file {path} not found")]
    ExcuseFileMissing { path: String },
    #[error("cannot read the excuse file {path}")]
    ExcuseFileUnreadable {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid excuse file {path}")]
    ExcuseFileInvalid {
        path: String,
        #[source]
        source: DocumentError,
    },
    #[error(transparent)]
    Report(#[from] ReportError),
    #[error(transparent)]
    Source(#[from] EntryCheckError),
    #[error("cannot write the excuse file {path}")]
    ExcuseFileUnwritable {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{}", add_refused_message(path, problems))]
    AddRefused {
        path: String,
        problems: Vec<AddProblem>,
    },
    #[error("{}", rm_refused_message(path, problems))]
    RmRefused {
        path: String,
        problems: Vec<RangeNotFound>,
    },
    #[error("{}", rehash_refused_message(path, problems))]
    RehashRefused {
        path: String,
        problems: Vec<RehashProblem>,
    },
    #[error("cannot use the current directory: it is unavailable or not valid UTF-8")]
    CurrentDirUnavailable,
    #[error("{message}")]
    InvalidArguments { message: String },
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::Discovery(DiscoveryError::NotFound { .. }) => "excuse_file_not_found",
            Error::Discovery(DiscoveryError::NotAFile { .. }) => "excuse_file_not_a_file",
            Error::Discovery(DiscoveryError::Unreadable { .. }) => "excuse_file_unreadable",
            Error::ExcuseFileMissing { .. } => "excuse_file_missing",
            Error::ExcuseFileUnreadable { .. } => "excuse_file_unreadable",
            Error::ExcuseFileInvalid { .. } => "excuse_file_invalid",
            Error::Report(ReportError::NotConfigured { .. }) => "report_not_configured",
            Error::Report(ReportError::UnsupportedFormat { .. }) => "report_format_unsupported",
            Error::Report(ReportError::NotFound { .. }) => "report_not_found",
            Error::Report(ReportError::Unreadable { .. }) => "report_unreadable",
            Error::Report(ReportError::Invalid { .. }) => "report_invalid",
            Error::Report(ReportError::Empty { .. }) => "report_empty",
            Error::Report(ReportError::SourceNotFound { .. }) => "report_source_not_found",
            Error::Report(ReportError::SourceUnreadable { .. }) => "report_source_unreadable",
            Error::Report(ReportError::LineZero { .. }) => "report_line_zero",
            Error::Source(EntryCheckError::Unreadable { .. }) => "source_unreadable",
            Error::CurrentDirUnavailable => "current_dir_unavailable",
            Error::InvalidArguments { .. } => "invalid_arguments",
            Error::ExcuseFileUnwritable { .. } => "excuse_file_unwritable",
            Error::AddRefused { .. } => "add_refused",
            Error::RmRefused { .. } => "rm_refused",
            Error::RehashRefused { .. } => "rehash_refused",
        }
    }
}

fn add_refused_message(path: &str, problems: &[AddProblem]) -> String {
    let count = problems.len();
    let noun = if count == 1 { "problem" } else { "problems" };
    format!("cannot add to the excuse file {path}: the request has {count} {noun}")
}

fn rm_refused_message(path: &str, problems: &[RangeNotFound]) -> String {
    let count = problems.len();
    let noun = if count == 1 { "problem" } else { "problems" };
    format!("cannot remove from the excuse file {path}: the request has {count} {noun}")
}

fn rehash_refused_message(path: &str, problems: &[RehashProblem]) -> String {
    let count = problems.len();
    let noun = if count == 1 { "problem" } else { "problems" };
    format!("cannot rehash entries of the excuse file {path}: the request has {count} {noun}")
}

impl serde::Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("Error", 3)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("message", &self.to_string())?;
        state.serialize_field("details", &Details(self))?;
        state.end()
    }
}

struct Details<'a>(&'a Error);

fn path_only<S: serde::Serializer>(serializer: S, path: &str) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeStruct;
    let mut state = serializer.serialize_struct("Details", 1)?;
    state.serialize_field("path", path)?;
    state.end()
}

fn path_and_cause<S: serde::Serializer>(
    serializer: S,
    path: &str,
    cause: &dyn std::fmt::Display,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeStruct;
    let mut state = serializer.serialize_struct("Details", 2)?;
    state.serialize_field("path", path)?;
    state.serialize_field("cause", &cause.to_string())?;
    state.end()
}

#[derive(serde::Serialize)]
struct LineDetail {
    line: u32,
    message: String,
}

impl serde::Serialize for Details<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        match self.0 {
            Error::Discovery(DiscoveryError::NotFound { start }) => {
                let mut state = serializer.serialize_struct("Details", 1)?;
                state.serialize_field("start", start)?;
                state.end()
            }
            Error::Discovery(DiscoveryError::NotAFile { path })
            | Error::ExcuseFileMissing { path }
            | Error::Report(ReportError::NotFound { path })
            | Error::Report(ReportError::Empty { path })
            | Error::Report(ReportError::SourceNotFound { path })
            | Error::Report(ReportError::LineZero { path }) => path_only(serializer, path),
            Error::Discovery(DiscoveryError::Unreadable { path, source })
            | Error::ExcuseFileUnreadable { path, source }
            | Error::Report(ReportError::Unreadable { path, source })
            | Error::Report(ReportError::SourceUnreadable { path, source })
            | Error::Source(EntryCheckError::Unreadable { path, source }) => {
                path_and_cause(serializer, path, source)
            }
            Error::ExcuseFileInvalid { path, source } => {
                let lines: Vec<LineDetail> = match source {
                    DocumentError::InvalidLines(errors) => errors
                        .iter()
                        .map(|line| LineDetail {
                            line: line.line,
                            message: line.error.to_string(),
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                let mut state = serializer.serialize_struct("Details", 3)?;
                state.serialize_field("path", path)?;
                state.serialize_field("cause", &source.to_string())?;
                state.serialize_field("lines", &lines)?;
                state.end()
            }
            Error::Report(ReportError::Invalid { path, source }) => {
                path_and_cause(serializer, path, source)
            }
            Error::Report(ReportError::NotConfigured {
                missing_format,
                missing_report,
            }) => {
                let mut state = serializer.serialize_struct("Details", 2)?;
                state.serialize_field("missing_format", missing_format)?;
                state.serialize_field("missing_report", missing_report)?;
                state.end()
            }
            Error::Report(ReportError::UnsupportedFormat { format }) => {
                let mut state = serializer.serialize_struct("Details", 1)?;
                state.serialize_field("format", format)?;
                state.end()
            }
            Error::ExcuseFileUnwritable { path, source } => {
                path_and_cause(serializer, path, source)
            }
            Error::AddRefused { path, problems } => {
                let mut state = serializer.serialize_struct("Details", 2)?;
                state.serialize_field("path", path)?;
                state.serialize_field("problems", problems)?;
                state.end()
            }
            Error::RmRefused { path, problems } => {
                let mut state = serializer.serialize_struct("Details", 2)?;
                state.serialize_field("path", path)?;
                state.serialize_field("problems", problems)?;
                state.end()
            }
            Error::RehashRefused { path, problems } => {
                let mut state = serializer.serialize_struct("Details", 2)?;
                state.serialize_field("path", path)?;
                state.serialize_field("problems", problems)?;
                state.end()
            }
            Error::CurrentDirUnavailable | Error::InvalidArguments { .. } => {
                serializer.serialize_struct("Details", 0)?.end()
            }
        }
    }
}

#[cfg(test)]
mod tests;
