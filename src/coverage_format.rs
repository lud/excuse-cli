#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoverageFormat {
    Lcov,
    Cobertura,
}

impl CoverageFormat {
    pub(crate) const ALL: [CoverageFormat; 2] = [CoverageFormat::Lcov, CoverageFormat::Cobertura];

    pub(crate) fn name(self) -> &'static str {
        match self {
            CoverageFormat::Lcov => "lcov",
            CoverageFormat::Cobertura => "cobertura",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<CoverageFormat> {
        Self::ALL.into_iter().find(|format| format.name() == name)
    }
}

#[cfg(test)]
mod tests;
