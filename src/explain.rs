use std::str::FromStr;

use strum::IntoEnumIterator;

use crate::error::Error;
use crate::exit_codes::Status;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplainRequest {
    All,
    Name(String),
    Problem { command: String, kind: String },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(untagged)]
pub enum ExplainResponse {
    All(ExplainAll),
    Kinds(ExplainKinds),
    Error(ErrorExplanation),
    Problem(ProblemExplanation),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ExplainAll {
    pub status: Status,
    pub errors: Vec<String>,
    pub problems: ProblemKinds,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ProblemKinds {
    pub check: Vec<String>,
    pub add: Vec<String>,
    pub rm: Vec<String>,
    pub relocate: Vec<String>,
    pub r#move: Vec<String>,
    pub rehash: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ExplainKinds {
    pub status: Status,
    pub command: String,
    pub kinds: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ErrorExplanation {
    pub status: Status,
    pub code: String,
    pub explanation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ProblemExplanation {
    pub status: Status,
    pub command: String,
    pub kind: String,
    pub explanation: String,
}

fn names<K: IntoEnumIterator + Into<&'static str>>() -> Vec<String> {
    K::iter()
        .map(|kind| Into::<&str>::into(kind).to_string())
        .collect()
}

fn text_of<K: FromStr + Copy>(kind: &str, text: fn(K) -> &'static str) -> Option<String> {
    let kind = K::from_str(kind).ok()?;
    Some(text(kind).trim_end_matches('\n').to_string())
}

fn kinds_of(command: &str) -> Option<Vec<String>> {
    Some(match command {
        "check" => names::<CheckKind>(),
        "add" => names::<AddKind>(),
        "rm" => names::<RmKind>(),
        "relocate" => names::<RelocateKind>(),
        "move" => names::<MoveKind>(),
        "rehash" => names::<RehashKind>(),
        _ => return None,
    })
}

fn problem_text(command: &str, kind: &str) -> Option<String> {
    match command {
        "check" => text_of(kind, CheckKind::text),
        "add" => text_of(kind, AddKind::text),
        "rm" => text_of(kind, RmKind::text),
        "relocate" => text_of(kind, RelocateKind::text),
        "move" => text_of(kind, MoveKind::text),
        "rehash" => text_of(kind, RehashKind::text),
        _ => None,
    }
}

pub fn explain(request: &ExplainRequest) -> Result<ExplainResponse, Error> {
    match request {
        ExplainRequest::All => Ok(ExplainResponse::All(ExplainAll {
            status: Status::Ok,
            errors: names::<ErrorCode>(),
            problems: ProblemKinds {
                check: names::<CheckKind>(),
                add: names::<AddKind>(),
                rm: names::<RmKind>(),
                relocate: names::<RelocateKind>(),
                r#move: names::<MoveKind>(),
                rehash: names::<RehashKind>(),
            },
        })),
        ExplainRequest::Name(name) => {
            if let Some(code) = text_of(name, ErrorCode::text) {
                return Ok(ExplainResponse::Error(ErrorExplanation {
                    status: Status::Ok,
                    code: name.clone(),
                    explanation: code,
                }));
            }
            match kinds_of(name) {
                Some(kinds) => Ok(ExplainResponse::Kinds(ExplainKinds {
                    status: Status::Ok,
                    command: name.clone(),
                    kinds,
                })),
                None => Err(Error::InvalidArguments {
                    message: format!(
                        "unknown error code or command `{name}`, run `excuse explain` for the list"
                    ),
                }),
            }
        }
        ExplainRequest::Problem { command, kind } => match problem_text(command, kind) {
            Some(explanation) => Ok(ExplainResponse::Problem(ProblemExplanation {
                status: Status::Ok,
                command: command.clone(),
                kind: kind.clone(),
                explanation,
            })),
            None => Err(Error::InvalidArguments {
                message: format!(
                    "unknown problem `{command} {kind}`, run `excuse explain` for the list"
                ),
            }),
        },
    }
}

pub(crate) fn pointers(commands: &[String]) -> String {
    let heading = if commands.len() == 1 { "it" } else { "them" };
    let mut text = format!("\nhow to fix {heading}:\n");
    for command in commands {
        text.push_str(&format!("  excuse explain {command}\n"));
    }
    text
}

pub(crate) fn problem_pointers<K: Copy + Into<&'static str>>(
    command: &str,
    kinds: impl IntoIterator<Item = K>,
) -> Vec<String> {
    let mut pointers: Vec<String> = Vec::new();
    for kind in kinds {
        let pointer = format!("{command} {}", Into::<&str>::into(kind));
        if !pointers.contains(&pointer) {
            pointers.push(pointer);
        }
    }
    pointers
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::EnumIter, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum ErrorCode {
    AddRefused,
    CoverageCommandFailed,
    CoverageCommandNotConfigured,
    CoverageReportNotUpdated,
    CurrentDirUnavailable,
    ExcuseFileExists,
    ExcuseFileInvalid,
    ExcuseFileMissing,
    ExcuseFileNotAFile,
    ExcuseFileNotFound,
    ExcuseFileUnreadable,
    ExcuseFileUnwritable,
    GitBaselineUnusable,
    GitUnavailable,
    HookInputInvalid,
    HookStateUnusable,
    InvalidArguments,
    MoveRefused,
    NotAGitRepository,
    RehashRefused,
    ReportEmpty,
    ReportInvalid,
    ReportLineZero,
    ReportNotConfigured,
    ReportNotFound,
    ReportSourceNotFound,
    ReportSourceUnreadable,
    ReportUnreadable,
    RmRefused,
    SourceUnreadable,
}

impl ErrorCode {
    fn text(self) -> &'static str {
        match self {
            Self::AddRefused => include_str!("explain/add_refused.md"),
            Self::CoverageCommandFailed => include_str!("explain/coverage_command_failed.md"),
            Self::CoverageCommandNotConfigured => {
                include_str!("explain/coverage_command_not_configured.md")
            }
            Self::CoverageReportNotUpdated => {
                include_str!("explain/coverage_report_not_updated.md")
            }
            Self::CurrentDirUnavailable => include_str!("explain/current_dir_unavailable.md"),
            Self::ExcuseFileExists => include_str!("explain/excuse_file_exists.md"),
            Self::ExcuseFileInvalid => include_str!("explain/excuse_file_invalid.md"),
            Self::ExcuseFileMissing => include_str!("explain/excuse_file_missing.md"),
            Self::ExcuseFileNotAFile => include_str!("explain/excuse_file_not_a_file.md"),
            Self::ExcuseFileNotFound => include_str!("explain/excuse_file_not_found.md"),
            Self::ExcuseFileUnreadable => include_str!("explain/excuse_file_unreadable.md"),
            Self::ExcuseFileUnwritable => include_str!("explain/excuse_file_unwritable.md"),
            Self::GitBaselineUnusable => include_str!("explain/git_baseline_unusable.md"),
            Self::GitUnavailable => include_str!("explain/git_unavailable.md"),
            Self::HookInputInvalid => include_str!("explain/hook_input_invalid.md"),
            Self::HookStateUnusable => include_str!("explain/hook_state_unusable.md"),
            Self::InvalidArguments => include_str!("explain/invalid_arguments.md"),
            Self::MoveRefused => include_str!("explain/move_refused.md"),
            Self::NotAGitRepository => include_str!("explain/not_a_git_repository.md"),
            Self::RehashRefused => include_str!("explain/rehash_refused.md"),
            Self::ReportEmpty => include_str!("explain/report_empty.md"),
            Self::ReportInvalid => include_str!("explain/report_invalid.md"),
            Self::ReportLineZero => include_str!("explain/report_line_zero.md"),
            Self::ReportNotConfigured => include_str!("explain/report_not_configured.md"),
            Self::ReportNotFound => include_str!("explain/report_not_found.md"),
            Self::ReportSourceNotFound => include_str!("explain/report_source_not_found.md"),
            Self::ReportSourceUnreadable => include_str!("explain/report_source_unreadable.md"),
            Self::ReportUnreadable => include_str!("explain/report_unreadable.md"),
            Self::RmRefused => include_str!("explain/rm_refused.md"),
            Self::SourceUnreadable => include_str!("explain/source_unreadable.md"),
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::EnumIter, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum CheckKind {
    ExcusedCovered,
    MissingFile,
    NotAFile,
    NothingToExcuse,
    OutsideRoot,
    Overlap,
    PastEndOfFile,
    Stale,
    Uncovered,
}

impl CheckKind {
    fn text(self) -> &'static str {
        match self {
            Self::ExcusedCovered => include_str!("explain/check/excused_covered.md"),
            Self::MissingFile => include_str!("explain/check/missing_file.md"),
            Self::NotAFile => include_str!("explain/check/not_a_file.md"),
            Self::NothingToExcuse => include_str!("explain/check/nothing_to_excuse.md"),
            Self::OutsideRoot => include_str!("explain/check/outside_root.md"),
            Self::Overlap => include_str!("explain/check/overlap.md"),
            Self::PastEndOfFile => include_str!("explain/check/past_end_of_file.md"),
            Self::Stale => include_str!("explain/check/stale.md"),
            Self::Uncovered => include_str!("explain/check/uncovered.md"),
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::EnumIter, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum AddKind {
    Blank,
    Covered,
    MissingFile,
    NotAFile,
    NothingToExcuse,
    OutsideRoot,
    Overlap,
    OverlapInRequest,
    PastEndOfFile,
}

impl AddKind {
    fn text(self) -> &'static str {
        match self {
            Self::Blank => include_str!("explain/add/blank.md"),
            Self::Covered => include_str!("explain/add/covered.md"),
            Self::MissingFile => include_str!("explain/add/missing_file.md"),
            Self::NotAFile => include_str!("explain/add/not_a_file.md"),
            Self::NothingToExcuse => include_str!("explain/add/nothing_to_excuse.md"),
            Self::OutsideRoot => include_str!("explain/add/outside_root.md"),
            Self::Overlap => include_str!("explain/add/overlap.md"),
            Self::OverlapInRequest => include_str!("explain/add/overlap_in_request.md"),
            Self::PastEndOfFile => include_str!("explain/add/past_end_of_file.md"),
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::EnumIter, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum RmKind {
    NotFound,
    Overlap,
}

impl RmKind {
    fn text(self) -> &'static str {
        match self {
            Self::NotFound => include_str!("explain/rm/not_found.md"),
            Self::Overlap => include_str!("explain/rm/overlap.md"),
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::EnumIter, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum RelocateKind {
    NoMatch,
    Overlap,
    RepeatedMatch,
    SeveralMatches,
}

impl RelocateKind {
    fn text(self) -> &'static str {
        match self {
            Self::NoMatch => include_str!("explain/relocate/no_match.md"),
            Self::Overlap => include_str!("explain/relocate/overlap.md"),
            Self::RepeatedMatch => include_str!("explain/relocate/repeated_match.md"),
            Self::SeveralMatches => include_str!("explain/relocate/several_matches.md"),
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::EnumIter, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum MoveKind {
    Blank,
    MissingFile,
    NotAFile,
    NotFound,
    OutsideRoot,
    Overlap,
    PastEndOfFile,
}

impl MoveKind {
    fn text(self) -> &'static str {
        match self {
            Self::Blank => include_str!("explain/move/blank.md"),
            Self::MissingFile => include_str!("explain/move/missing_file.md"),
            Self::NotAFile => include_str!("explain/move/not_a_file.md"),
            Self::NotFound => include_str!("explain/move/not_found.md"),
            Self::OutsideRoot => include_str!("explain/move/outside_root.md"),
            Self::Overlap => include_str!("explain/move/overlap.md"),
            Self::PastEndOfFile => include_str!("explain/move/past_end_of_file.md"),
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::EnumIter, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum RehashKind {
    MissingFile,
    NotAFile,
    NotFound,
    OutsideRoot,
    Overlap,
    PastEndOfFile,
}

impl RehashKind {
    fn text(self) -> &'static str {
        match self {
            Self::MissingFile => include_str!("explain/rehash/missing_file.md"),
            Self::NotAFile => include_str!("explain/rehash/not_a_file.md"),
            Self::NotFound => include_str!("explain/rehash/not_found.md"),
            Self::OutsideRoot => include_str!("explain/rehash/outside_root.md"),
            Self::Overlap => include_str!("explain/rehash/overlap.md"),
            Self::PastEndOfFile => include_str!("explain/rehash/past_end_of_file.md"),
        }
    }
}

#[cfg(test)]
mod tests;
