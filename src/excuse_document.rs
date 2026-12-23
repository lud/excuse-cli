use thiserror::Error;

use crate::excuse_entry::{
    AfterPath, Entry, EntryError, Line, check_path, format_entry, malformed, parse_entry,
    split_line,
};
use crate::excuse_formatter::quote_path;
use crate::excuse_frontmatter::{
    Frontmatter, FrontmatterError, format_frontmatter, parse_frontmatter,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommentedEntry {
    pub(crate) line: Option<u32>,
    pub(crate) comments: Vec<String>,
    pub(crate) entry: Entry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Document {
    pub(crate) frontmatter: Frontmatter,
    pub(crate) entries: Vec<CommentedEntry>,
    pub(crate) trailing_comments: Vec<String>,
}

#[derive(Error, Debug)]
#[error("line {line}: {error}")]
pub struct LineError {
    pub line: u32,
    pub error: EntryError,
}

#[derive(Error, Debug)]
pub enum DocumentError {
    #[error("the excuse file is not valid UTF-8")]
    NotUtf8,
    #[error(transparent)]
    Frontmatter(FrontmatterError),
    #[error("the excuse file has {} invalid lines", .0.len())]
    InvalidLines(Vec<LineError>),
}

// The path written last, shared by the entries below it.
struct SharedPath<'a> {
    raw: &'a str,
    line: u32,
    // Written alone on its line: the next colon belongs to the same entry.
    awaits_lines: bool,
}

impl SharedPath<'_> {
    // An invalid path awaiting its lines has its error already.
    fn missing_range(&self) -> Option<LineError> {
        (self.awaits_lines && check_path(self.raw).is_ok()).then_some(LineError {
            line: self.line,
            error: EntryError::MissingRange,
        })
    }
}

pub(crate) fn parse_document(bytes: &[u8]) -> Result<Document, DocumentError> {
    let text = std::str::from_utf8(bytes).map_err(|_| DocumentError::NotUtf8)?;
    let (frontmatter, body) = parse_frontmatter(text).map_err(DocumentError::Frontmatter)?;

    let mut entries = Vec::new();
    let mut comments = Vec::new();
    let mut errors = Vec::new();
    let mut line_no = frontmatter.line_count;
    let mut shared: Option<SharedPath> = None;

    for line in body.split_inclusive('\n') {
        line_no += 1;
        let line = strip_line_ending(line);
        let parsed = match split_line(line) {
            Line::Blank => continue,
            Line::Comment(comment) => {
                comments.push(comment.to_string());
                continue;
            }
            Line::Lines(after_colon) => match &mut shared {
                None => Err(EntryError::MissingPath),
                Some(path) => {
                    let same_entry = std::mem::replace(&mut path.awaits_lines, false);
                    match check_path(path.raw) {
                        Ok(()) => parse_entry(path.raw, after_colon),
                        Err(_) if same_entry => continue,
                        Err(error) => Err(error),
                    }
                }
            },
            Line::Path { path, after } => {
                errors.extend(shared.as_ref().and_then(SharedPath::missing_range));
                shared = Some(SharedPath {
                    raw: path,
                    line: line_no,
                    awaits_lines: matches!(after, AfterPath::Nothing),
                });
                match after {
                    AfterPath::Nothing => match check_path(path) {
                        Ok(()) => continue,
                        Err(error) => Err(error),
                    },
                    AfterPath::Lines(after_colon) => {
                        check_path(path).and_then(|()| parse_entry(path, after_colon))
                    }
                    AfterPath::Other => Err(malformed(line)),
                }
            }
        };

        match parsed {
            Ok(entry) => entries.push(CommentedEntry {
                line: Some(line_no),
                comments: std::mem::take(&mut comments),
                entry,
            }),
            Err(error) => errors.push(LineError {
                line: line_no,
                error,
            }),
        }
    }
    errors.extend(shared.as_ref().and_then(SharedPath::missing_range));

    if !errors.is_empty() {
        return Err(DocumentError::InvalidLines(errors));
    }

    Ok(Document {
        frontmatter,
        entries,
        trailing_comments: comments,
    })
}

fn strip_line_ending(line: &str) -> &str {
    line.strip_suffix('\n')
        .unwrap_or(line)
        .trim_end_matches('\r')
}

pub(crate) fn format_document(document: &Document) -> String {
    let mut sorted: Vec<&CommentedEntry> = document.entries.iter().collect();
    sorted.sort_by_key(|commented| (commented.entry.path(), commented.entry.range()));

    let mut out = format_frontmatter(&document.frontmatter);
    if sorted.is_empty() && document.trailing_comments.is_empty() {
        return out;
    }

    let mut path = None;
    for commented in sorted {
        let new_path = path != Some(commented.entry.path());
        if new_path {
            path = Some(commented.entry.path());
            out.push('\n');
            out.push_str(&quote_path(commented.entry.path()));
            out.push('\n');
        }
        push_comments(&mut out, &commented.comments, !new_path);
        out.push_str(&format_entry(&commented.entry));
        out.push('\n');
    }
    push_comments(&mut out, &document.trailing_comments, true);

    out
}

fn push_comments(out: &mut String, comments: &[String], blank_line_before: bool) {
    if blank_line_before && !comments.is_empty() {
        out.push('\n');
    }
    for comment in comments {
        out.push_str(comment);
        out.push('\n');
    }
}

#[cfg(test)]
mod tests;
