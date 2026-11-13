use std::collections::BTreeMap;

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineState {
    Covered,
    Uncovered,
    NotInstrumented,
}

#[derive(Error, Debug, PartialEq, Eq)]
pub enum CoverageError {
    #[error("line 0 in the coverage of {path}")]
    LineZero { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReportFile {
    pub(crate) path: String,
    pub(crate) lines: Vec<(u32, bool)>,
}

#[derive(Debug)]
pub(crate) struct Coverage {
    files: BTreeMap<String, BTreeMap<u32, bool>>,
}

impl Coverage {
    pub(crate) fn new() -> Coverage {
        Coverage {
            files: BTreeMap::new(),
        }
    }

    pub(crate) fn record(&mut self, path: &str, line: u32, hit: bool) -> Result<(), CoverageError> {
        if line == 0 {
            return Err(CoverageError::LineZero {
                path: path.to_string(),
            });
        }
        let lines = match self.files.get_mut(path) {
            Some(lines) => lines,
            None => self.files.entry(path.to_string()).or_default(),
        };
        *lines.entry(line).or_insert(false) |= hit;
        Ok(())
    }

    pub(crate) fn line_state(&self, path: &str, line: u32) -> LineState {
        match self.files.get(path).and_then(|lines| lines.get(&line)) {
            Some(true) => LineState::Covered,
            Some(false) => LineState::Uncovered,
            None => LineState::NotInstrumented,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub(crate) fn files(&self) -> Vec<&str> {
        self.files.keys().map(String::as_str).collect()
    }

    pub(crate) fn instrumented_lines(&self, path: &str) -> Vec<(u32, LineState)> {
        self.files
            .get(path)
            .map(|lines| {
                lines
                    .iter()
                    .map(|(&line, &hit)| {
                        let state = if hit {
                            LineState::Covered
                        } else {
                            LineState::Uncovered
                        };
                        (line, state)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
