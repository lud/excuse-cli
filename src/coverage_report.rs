use std::collections::HashSet;

use thiserror::Error;

use crate::coverage_format::CoverageFormat;
use crate::coverage_lcov::{LcovError, parse_lcov};
use crate::coverage_model::{Coverage, ReportFile};
use crate::excuse_frontmatter::Config;
use crate::paths;

#[derive(Error, Debug)]
pub enum ReportError {
    #[error("the excuse file does not configure a coverage report")]
    NotConfigured {
        missing_format: bool,
        missing_report: bool,
    },
    #[error("coverage format {format} is not supported yet")]
    UnsupportedFormat { format: String },
    #[error("coverage report {path} not found")]
    NotFound { path: String },
    #[error("cannot read the coverage report {path}")]
    Unreadable {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid coverage report {path}")]
    Invalid {
        path: String,
        #[source]
        source: LcovError,
    },
    #[error("No instrumented line found in the coverage report {path}")]
    Empty { path: String },
    #[error("the coverage report lists {path}, which is not a file")]
    SourceNotFound { path: String },
    #[error("cannot look at {path}, listed in the coverage report")]
    SourceUnreadable {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("the coverage report lists line 0 of {path}")]
    LineZero { path: String },
}

pub(crate) fn load_coverage(root: &str, config: &Config) -> Result<Coverage, ReportError> {
    let (format, report) = match (config.format, config.report.as_deref()) {
        (Some(format), Some(report)) => (format, report),
        (format, report) => {
            return Err(ReportError::NotConfigured {
                missing_format: format.is_none(),
                missing_report: report.is_none(),
            });
        }
    };
    if format != CoverageFormat::Lcov {
        return Err(ReportError::UnsupportedFormat {
            format: format.name().to_string(),
        });
    }

    let report_path = paths::resolve(root, report);
    let bytes = std::fs::read(&report_path).map_err(|source| {
        if source.kind() == std::io::ErrorKind::NotFound {
            ReportError::NotFound {
                path: report_path.clone(),
            }
        } else {
            ReportError::Unreadable {
                path: report_path.clone(),
                source,
            }
        }
    })?;
    let files = parse_lcov(&bytes).map_err(|source| ReportError::Invalid {
        path: report_path.clone(),
        source,
    })?;

    let coverage = build_coverage(root, &files)?;
    if coverage.is_empty() {
        return Err(ReportError::Empty { path: report_path });
    }
    Ok(coverage)
}

pub(crate) fn build_coverage(root: &str, files: &[ReportFile]) -> Result<Coverage, ReportError> {
    let mut coverage = Coverage::new();
    let mut checked: HashSet<String> = HashSet::new();
    for file in files {
        let path = paths::resolve(root, &file.path);
        if !paths::is_inside(root, &path) {
            continue;
        }
        if !checked.contains(&path) {
            check_source_file(&path)?;
            checked.insert(path.clone());
        }
        for &(line, hit) in &file.lines {
            coverage
                .record(&path, line, hit)
                .map_err(|_| ReportError::LineZero { path: path.clone() })?;
        }
    }
    Ok(coverage)
}

fn check_source_file(path: &str) -> Result<(), ReportError> {
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(ReportError::SourceNotFound {
            path: path.to_string(),
        }),
        Err(err)
            if matches!(
                err.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            Err(ReportError::SourceNotFound {
                path: path.to_string(),
            })
        }
        Err(source) => Err(ReportError::SourceUnreadable {
            path: path.to_string(),
            source,
        }),
    }
}

#[cfg(test)]
mod tests;
