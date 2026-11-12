use thiserror::Error;

use crate::excuse_formatter::{format_path, needs_quotes};
use crate::excuse_parser::{ParseError, parse_raw_block_ref};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    path: String,
    range: (u32, u32),
    hash: String,
    reason: String,
}

impl Entry {
    pub(crate) fn new(
        path: &str,
        range: (u32, u32),
        hash: &str,
        reason: &str,
    ) -> Result<Entry, EntryError> {
        if path.is_empty() {
            return Err(EntryError::InvalidRange(ParseError::InvalidBlockRef(
                path.to_string(),
            )));
        }

        let (start, end) = range;
        if start == 0 || end == 0 {
            return Err(EntryError::InvalidRange(ParseError::InvalidLineNo(
                format_path(path, range),
            )));
        }
        if start > end {
            return Err(EntryError::InvalidRange(ParseError::InvalidRange(
                format_path(path, range),
            )));
        }

        if !is_valid_hash(hash) {
            return Err(EntryError::InvalidHash(hash.to_string()));
        }

        let reason = reason.trim();
        if reason.is_empty() {
            return Err(EntryError::MissingReason);
        }

        Ok(Entry {
            path: path.to_string(),
            range,
            hash: hash.to_string(),
            reason: reason.replace("\r\n", " ").replace(['\r', '\n'], " "),
        })
    }

    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    pub(crate) fn range(&self) -> (u32, u32) {
        self.range
    }

    pub(crate) fn hash(&self) -> &str {
        &self.hash
    }

    pub(crate) fn reason(&self) -> &str {
        &self.reason
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Line {
    Blank,
    Comment(String),
    Entry(Entry),
}

#[derive(Error, Debug)]
pub enum EntryError {
    #[error("invalid range: {0}")]
    InvalidRange(ParseError),
    #[error("path must be quoted: {0:?}")]
    PathNeedsQuotes(String),
    #[error("missing hash")]
    MissingHash,
    #[error("invalid hash: {0:?}")]
    InvalidHash(String),
    #[error("missing reason")]
    MissingReason,
}

const HASH_LEN: usize = 12;

pub(crate) fn parse_line(line: &str) -> Result<Line, EntryError> {
    let line = trim_separators(line);

    if line.is_empty() {
        return Ok(Line::Blank);
    }

    if line.starts_with('#') {
        return Ok(Line::Comment(line.to_string()));
    }

    parse_entry(line).map(Line::Entry)
}

fn parse_entry(line: &str) -> Result<Entry, EntryError> {
    let (raw_range, rest) = split_range_field(line);
    let (path, start, end) = parse_raw_block_ref(raw_range).map_err(EntryError::InvalidRange)?;

    if !raw_range.starts_with('"') && needs_quotes(&path) {
        return Err(EntryError::PathNeedsQuotes(path));
    }

    let rest = trim_separators(rest);
    if rest.is_empty() {
        return Err(EntryError::MissingHash);
    }

    let (hash, reason) = split_field(rest);

    Entry::new(&path, (start, end), hash, reason)
}

fn is_separator(c: char) -> bool {
    c == ' ' || c == '\t'
}

fn trim_separators(s: &str) -> &str {
    s.trim_start_matches(is_separator)
}

fn split_field(s: &str) -> (&str, &str) {
    s.split_at(s.find(is_separator).unwrap_or(s.len()))
}

fn split_range_field(line: &str) -> (&str, &str) {
    match closing_quote_end(line) {
        Some(quoted_end) => {
            let (field_tail, _) = split_field(&line[quoted_end..]);
            line.split_at(quoted_end + field_tail.len())
        }
        None => split_field(line),
    }
}

fn closing_quote_end(line: &str) -> Option<usize> {
    let mut chars = line.char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }

    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '"' => return Some(i + 1),
            _ => {}
        }
    }

    None
}

fn is_valid_hash(hash: &str) -> bool {
    hash.len() == HASH_LEN && hash.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

pub(crate) fn format_entry(entry: &Entry) -> String {
    format!(
        "{} {} {}",
        format_path(entry.path(), entry.range()),
        entry.hash(),
        entry.reason()
    )
}

#[cfg(test)]
mod tests;
