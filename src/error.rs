use thiserror::Error;

use crate::coverage_report::ReportError;
use crate::entry_checks::EntryCheckError;
use crate::excuse_document::DocumentError;
use crate::paths::DiscoveryError;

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
        }
    }
}

#[cfg(test)]
mod tests;
