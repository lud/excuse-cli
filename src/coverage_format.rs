use thiserror::Error;

use crate::coverage_lcov::{LcovError, parse_lcov};
use crate::coverage_model::ReportFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoverageFormat {
    Lcov,
}

#[derive(Error, Debug, PartialEq, Eq)]
pub enum ReportParseError {
    #[error(transparent)]
    Lcov(#[from] LcovError),
}

impl CoverageFormat {
    pub(crate) const ALL: [CoverageFormat; 1] = [CoverageFormat::Lcov];

    pub(crate) fn name(self) -> &'static str {
        match self {
            CoverageFormat::Lcov => "lcov",
        }
    }

    pub(crate) fn names() -> Vec<&'static str> {
        Self::ALL.into_iter().map(CoverageFormat::name).collect()
    }

    pub(crate) fn from_name(name: &str) -> Option<CoverageFormat> {
        Self::ALL.into_iter().find(|format| format.name() == name)
    }

    pub(crate) fn parse(self, bytes: &[u8]) -> Result<Vec<ReportFile>, ReportParseError> {
        match self {
            CoverageFormat::Lcov => Ok(parse_lcov(bytes)?),
        }
    }
}

#[cfg(test)]
mod tests;
