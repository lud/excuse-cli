use thiserror::Error;

use crate::excuse_formatter::{format_path, format_range, needs_quotes};
use crate::excuse_parser::{ParseError, parse_raw_range};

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
            return Err(EntryError::InvalidRange(ParseError::Malformed(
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
            return Err(EntryError::InvalidRange(ParseError::EndBeforeStart(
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

#[derive(Error, Debug)]
pub enum EntryError {
    #[error("invalid range: {0}")]
    InvalidRange(ParseError),
    #[error("path must be quoted: {0:?}")]
    PathNeedsQuotes(String),
    #[error("missing path")]
    MissingPath,
    #[error("missing range")]
    MissingRange,
    #[error("missing hash")]
    MissingHash,
    #[error("invalid hash: {0:?}")]
    InvalidHash(String),
    #[error("missing reason")]
    MissingReason,
}

const HASH_LEN: usize = 12;
const LINES_WIDTH: usize = ":1234-1234".len();

pub(crate) enum Line<'a> {
    Blank,
    Comment(&'a str),
    // The colon of an entry whose path is above, with what follows it.
    Lines(&'a str),
    Path { path: &'a str, after: AfterPath<'a> },
}

pub(crate) enum AfterPath<'a> {
    Nothing,
    Lines(&'a str),
    Other,
}

pub(crate) fn split_line(line: &str) -> Line<'_> {
    let line = trim_separators(line);

    if line.is_empty() {
        return Line::Blank;
    }
    if line.starts_with('#') {
        return Line::Comment(line);
    }
    if let Some(after_colon) = line.strip_prefix(':') {
        return Line::Lines(after_colon);
    }

    let (field, rest) = split_range_field(line);
    let rest = trim_separators(rest);

    // Lines separated from their path leave the whole field to the path, colons included.
    if let Some(after_colon) = rest.strip_prefix(':') {
        let after = AfterPath::Lines(after_colon);
        return Line::Path { path: field, after };
    }
    if let Some(path) = path_before_colon(field) {
        let after = AfterPath::Lines(&line[path.len() + 1..]);
        return Line::Path { path, after };
    }

    let after = if rest.is_empty() {
        AfterPath::Nothing
    } else {
        AfterPath::Other
    };
    Line::Path { path: field, after }
}

// The path of a field also holding its colon, `path:lines`.
fn path_before_colon(field: &str) -> Option<&str> {
    match closing_quote_end(field) {
        Some(end) if end == field.len() => None,
        Some(end) if field[end..].starts_with(':') => Some(&field[..end]),
        _ => field.rsplit_once(':').map(|(path, _)| path),
    }
}

pub(crate) fn check_path(raw_path: &str) -> Result<(), EntryError> {
    let (path, _, _) =
        parse_raw_range(&format!("{raw_path}:1")).map_err(|_| malformed(raw_path))?;

    if !raw_path.starts_with('"') && needs_quotes(&path) {
        return Err(EntryError::PathNeedsQuotes(path));
    }

    Ok(())
}

// `raw_path` must have passed `check_path`.
pub(crate) fn parse_entry(raw_path: &str, after_colon: &str) -> Result<Entry, EntryError> {
    let (lines, rest) = split_field(after_colon);
    let raw_range = format!("{raw_path}:{lines}");
    // A second colon would move the end of the path.
    if lines.contains(':') {
        return Err(malformed(&raw_range));
    }
    let (path, start, end) = parse_raw_range(&raw_range).map_err(EntryError::InvalidRange)?;

    let rest = trim_separators(rest);
    if rest.is_empty() {
        return Err(EntryError::MissingHash);
    }

    let (hash, reason) = split_field(rest);

    Entry::new(&path, (start, end), hash, reason)
}

pub(crate) fn malformed(text: &str) -> EntryError {
    EntryError::InvalidRange(ParseError::Malformed(text.to_string()))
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

// An entry as written below its path.
pub(crate) fn format_entry(entry: &Entry) -> String {
    format!(
        "{:<LINES_WIDTH$} {} {}",
        format!(":{}", format_range(entry.range())),
        entry.hash(),
        entry.reason()
    )
}

#[cfg(test)]
mod tests;
