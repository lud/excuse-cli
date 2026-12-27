use thiserror::Error;

use crate::add::AddProblem;
use crate::claude_code_hook::HookInputError;
use crate::coverage_report::ReportError;
use crate::entry_checks::EntryCheckError;
use crate::excuse_document::DocumentError;
use crate::explain::ErrorCode;
use crate::move_entry::MoveProblem;
use crate::paths::DiscoveryError;
use crate::rehash::RehashProblem;
use crate::rm::RangeNotFound;
use crate::tree_state::GitError;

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
    #[error("excuse file {path} already exists")]
    ExcuseFileExists { path: String },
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
    #[error("{}", move_refused_message(path, problems))]
    MoveRefused {
        path: String,
        problems: Vec<MoveProblem>,
    },
    #[error("cannot use the git baseline {baseline}")]
    GitBaselineUnusable {
        baseline: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("cannot use the current directory: it is unavailable or not valid UTF-8")]
    CurrentDirUnavailable,
    #[error("{message}")]
    InvalidArguments { message: String },
    #[error(
        "the excuse file does not configure a coverage command, add coverage_command to its frontmatter"
    )]
    CoverageCommandNotConfigured,
    #[error("{}", coverage_command_failed_message(*exit_code, *signal))]
    CoverageCommandFailed {
        command: String,
        exit_code: Option<i32>,
        signal: Option<i32>,
        #[source]
        source: Option<std::io::Error>,
        output: Option<String>,
    },
    #[error("the coverage command did not write the coverage report {path}")]
    CoverageReportNotUpdated {
        path: String,
        output: Option<String>,
    },
    #[error("invalid input from Claude Code")]
    HookInputInvalid {
        #[source]
        source: HookInputError,
    },
    #[error("git cannot read the working tree")]
    GitUnavailable {
        #[source]
        source: GitError,
    },
    #[error("not in a git repository: excuse hooks check nothing outside one")]
    NotAGitRepository,
    #[error("cannot use the state of the hook at {path}")]
    HookStateUnusable {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

impl Error {
    pub fn code(&self) -> &'static str {
        self.error_code().into()
    }

    pub(crate) fn error_code(&self) -> ErrorCode {
        match self {
            Error::Discovery(DiscoveryError::NotFound { .. }) => ErrorCode::ExcuseFileNotFound,
            Error::Discovery(DiscoveryError::NotAFile { .. }) => ErrorCode::ExcuseFileNotAFile,
            Error::Discovery(DiscoveryError::Unreadable { .. }) => ErrorCode::ExcuseFileUnreadable,
            Error::ExcuseFileMissing { .. } => ErrorCode::ExcuseFileMissing,
            Error::ExcuseFileUnreadable { .. } => ErrorCode::ExcuseFileUnreadable,
            Error::ExcuseFileInvalid { .. } => ErrorCode::ExcuseFileInvalid,
            Error::Report(ReportError::NotConfigured { .. }) => ErrorCode::ReportNotConfigured,
            Error::Report(ReportError::NotFound { .. }) => ErrorCode::ReportNotFound,
            Error::Report(ReportError::Unreadable { .. }) => ErrorCode::ReportUnreadable,
            Error::Report(ReportError::Invalid { .. }) => ErrorCode::ReportInvalid,
            Error::Report(ReportError::Empty { .. }) => ErrorCode::ReportEmpty,
            Error::Report(ReportError::SourceNotFound { .. }) => ErrorCode::ReportSourceNotFound,
            Error::Report(ReportError::SourceUnreadable { .. }) => {
                ErrorCode::ReportSourceUnreadable
            }
            Error::Report(ReportError::LineZero { .. }) => ErrorCode::ReportLineZero,
            Error::Source(EntryCheckError::Unreadable { .. }) => ErrorCode::SourceUnreadable,
            Error::CurrentDirUnavailable => ErrorCode::CurrentDirUnavailable,
            Error::InvalidArguments { .. } => ErrorCode::InvalidArguments,
            Error::ExcuseFileUnwritable { .. } => ErrorCode::ExcuseFileUnwritable,
            Error::ExcuseFileExists { .. } => ErrorCode::ExcuseFileExists,
            Error::AddRefused { .. } => ErrorCode::AddRefused,
            Error::RmRefused { .. } => ErrorCode::RmRefused,
            Error::RehashRefused { .. } => ErrorCode::RehashRefused,
            Error::CoverageCommandNotConfigured => ErrorCode::CoverageCommandNotConfigured,
            Error::MoveRefused { .. } => ErrorCode::MoveRefused,
            Error::GitBaselineUnusable { .. } => ErrorCode::GitBaselineUnusable,
            Error::CoverageCommandFailed { .. } => ErrorCode::CoverageCommandFailed,
            Error::CoverageReportNotUpdated { .. } => ErrorCode::CoverageReportNotUpdated,
            Error::HookStateUnusable { .. } => ErrorCode::HookStateUnusable,
            Error::HookInputInvalid { .. } => ErrorCode::HookInputInvalid,
            Error::GitUnavailable { .. } => ErrorCode::GitUnavailable,
            Error::NotAGitRepository => ErrorCode::NotAGitRepository,
        }
    }
}

fn coverage_command_failed_message(exit_code: Option<i32>, signal: Option<i32>) -> String {
    match (exit_code, signal) {
        (Some(code), _) => format!("the coverage command failed with exit code {code}"),
        (None, Some(signal)) => format!("the coverage command was killed by signal {signal}"),
        (None, None) => "cannot start the coverage command".to_string(),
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

fn move_refused_message(path: &str, problems: &[MoveProblem]) -> String {
    let count = problems.len();
    let noun = if count == 1 { "problem" } else { "problems" };
    format!("cannot move an entry of the excuse file {path}: the request has {count} {noun}")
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

fn cause_only<S: serde::Serializer>(
    serializer: S,
    cause: &dyn std::fmt::Display,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeStruct;
    let mut state = serializer.serialize_struct("Details", 1)?;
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
            Error::ExcuseFileUnwritable { path, source } => {
                path_and_cause(serializer, path, source)
            }
            Error::ExcuseFileExists { path } => path_only(serializer, path),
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
            Error::MoveRefused { path, problems } => {
                let mut state = serializer.serialize_struct("Details", 2)?;
                state.serialize_field("path", path)?;
                state.serialize_field("problems", problems)?;
                state.end()
            }
            Error::GitBaselineUnusable { baseline, source } => {
                let mut state = serializer.serialize_struct("Details", 2)?;
                state.serialize_field("baseline", baseline)?;
                state.serialize_field("cause", &source.to_string())?;
                state.end()
            }
            Error::CurrentDirUnavailable
            | Error::InvalidArguments { .. }
            | Error::CoverageCommandNotConfigured
            | Error::NotAGitRepository => serializer.serialize_struct("Details", 0)?.end(),
            Error::CoverageCommandFailed {
                command,
                exit_code,
                signal,
                source,
                output,
            } => {
                let mut state = serializer.serialize_struct("Details", 5)?;
                state.serialize_field("command", command)?;
                state.serialize_field("exit_code", exit_code)?;
                state.serialize_field("signal", signal)?;
                state.serialize_field("cause", &source.as_ref().map(ToString::to_string))?;
                state.serialize_field("output", output)?;
                state.end()
            }
            Error::CoverageReportNotUpdated { path, output } => {
                let mut state = serializer.serialize_struct("Details", 2)?;
                state.serialize_field("path", path)?;
                state.serialize_field("output", output)?;
                state.end()
            }
            Error::HookStateUnusable { path, source } => path_and_cause(serializer, path, source),
            Error::GitUnavailable { source } => cause_only(serializer, source),
            Error::HookInputInvalid { source } => cause_only(serializer, source),
        }
    }
}

#[cfg(test)]
mod tests;
