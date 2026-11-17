use std::error::Error as _;

use crate::coverage_report::ReportError;
use crate::entry_checks::EntryCheckError;
use crate::error::Error;
use crate::excuse_document::DocumentError;
use crate::paths::{self, DiscoveryError};

pub fn render_error(error: &Error, cwd: &str) -> String {
    let mut message = error.to_string();
    if let Some(path) = error_path(error) {
        message = message.replacen(path, &paths::relative(cwd, path), 1);
    }
    let mut text = format!("error: {message}\n");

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
        Error::ExcuseFileUnwritable { .. } | Error::AddRefused { .. } => todo!(),
    }
}

#[cfg(test)]
mod tests;
