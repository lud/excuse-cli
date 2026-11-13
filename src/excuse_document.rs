use thiserror::Error;

use crate::excuse_entry::{Entry, EntryError, Line, format_entry, parse_line};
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

pub(crate) fn parse_document(bytes: &[u8]) -> Result<Document, DocumentError> {
    let text = std::str::from_utf8(bytes).map_err(|_| DocumentError::NotUtf8)?;
    let (frontmatter, body) = parse_frontmatter(text).map_err(DocumentError::Frontmatter)?;

    let mut entries = Vec::new();
    let mut comments = Vec::new();
    let mut errors = Vec::new();
    let mut line_no = frontmatter.line_count;

    for line in body.split_inclusive('\n') {
        line_no += 1;
        match parse_line(strip_line_ending(line)) {
            Ok(Line::Blank) => {}
            Ok(Line::Comment(comment)) => comments.push(comment),
            Ok(Line::Entry(entry)) => entries.push(CommentedEntry {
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

    let mut after_frontmatter = true;
    for commented in sorted {
        push_comments(&mut out, &commented.comments, after_frontmatter);
        out.push_str(&format_entry(&commented.entry));
        out.push('\n');
        after_frontmatter = false;
    }
    push_comments(&mut out, &document.trailing_comments, after_frontmatter);

    out
}

fn push_comments(out: &mut String, comments: &[String], after_frontmatter: bool) {
    if after_frontmatter || !comments.is_empty() {
        out.push('\n');
    }
    for comment in comments {
        out.push_str(comment);
        out.push('\n');
    }
}

#[cfg(test)]
mod tests;
