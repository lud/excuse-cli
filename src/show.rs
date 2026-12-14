use std::collections::HashMap;
use std::num::NonZeroU32;

use crate::check::{EntryRef, load_document, make_entry_ref};
use crate::entry_checks::{EntryState, Source, entry_state};
use crate::error::Error;
use crate::excuse_hasher::LineSet;
use crate::exit_codes::Status;
use crate::paths;
use crate::warning::Warning;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub paths: Vec<String>,
    pub snippets: Option<Snippets>,
    pub pages: Pages,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snippets {
    pub context: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pages {
    All,
    Page {
        page: NonZeroU32,
        per_page: NonZeroU32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ShowResponse {
    pub status: Status,
    pub excuse_file: String,
    pub entries: Vec<ShownEntry>,
    #[serde(skip)]
    pub matching: usize,
    #[serde(skip)]
    pub pages: Pages,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ShownEntry {
    #[serde(flatten)]
    pub entry: EntryRef,
    #[serde(skip)]
    pub code: Option<EntryCode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryCode {
    Sound(Vec<CodeLine>),
    Stale(Vec<CodeLine>),
    OutsideRoot,
    NotAFile,
    MissingFile,
    PastEndOfFile { file_lines: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeLine {
    pub number: u32,
    pub text: String,
    pub excused: bool,
}

pub fn show(options: &ShowOptions, warn: &mut dyn FnMut(Warning)) -> Result<ShowResponse, Error> {
    let cwd = options.cwd.as_str();
    let (excuse_path, document) = load_document(cwd, options.exfile.as_deref(), warn)?;
    let root = paths::parent_dir(&excuse_path).to_string();

    let filters: Vec<String> = options
        .paths
        .iter()
        .map(|path| paths::resolve(cwd, path).trim_end_matches('/').to_string())
        .collect();

    let resolved: Vec<String> = document
        .entries
        .iter()
        .map(|commented| paths::resolve(&root, commented.entry.path()))
        .collect();
    let matching: Vec<usize> = (0..resolved.len())
        .filter(|&index| {
            filters.is_empty()
                || filters.iter().any(|filter| {
                    let path = resolved[index].trim_end_matches('/');
                    path == filter || paths::is_inside(filter, path)
                })
        })
        .collect();

    let page: &[usize] = match options.pages {
        Pages::All => &matching,
        Pages::Page { page, per_page } => {
            let skip = u64::from(page.get() - 1) * u64::from(per_page.get());
            let skip = usize::try_from(skip)
                .unwrap_or(usize::MAX)
                .min(matching.len());
            let take = usize::try_from(per_page.get()).unwrap_or(usize::MAX);
            let end = skip.saturating_add(take).min(matching.len());
            &matching[skip..end]
        }
    };

    let mut sources: HashMap<String, Source> = HashMap::new();
    let mut entries = Vec::with_capacity(page.len());
    for &index in page {
        let commented = &document.entries[index];
        let path = resolved[index].as_str();
        let code = match options.snippets {
            None => None,
            Some(snippets) => {
                let state = entry_state(&root, path, &commented.entry, &mut sources)?;
                let (start, end) = commented.entry.range();
                let code_lines = |lines: &LineSet| {
                    let first = start.saturating_sub(snippets.context).max(1);
                    let last = end.saturating_add(snippets.context).min(lines.line_count());
                    (first..=last)
                        .map(|number| CodeLine {
                            number,
                            text: lines.text_of(number),
                            excused: (start..=end).contains(&number),
                        })
                        .collect()
                };
                Some(match state {
                    EntryState::Sound(lines) => EntryCode::Sound(code_lines(lines)),
                    EntryState::Stale(lines) => EntryCode::Stale(code_lines(lines)),
                    EntryState::OutsideRoot => EntryCode::OutsideRoot,
                    EntryState::NotAFile => EntryCode::NotAFile,
                    EntryState::MissingFile => EntryCode::MissingFile,
                    EntryState::PastEndOfFile { file_lines } => {
                        EntryCode::PastEndOfFile { file_lines }
                    }
                })
            }
        };
        entries.push(ShownEntry {
            entry: make_entry_ref(cwd, commented, path),
            code,
        });
    }

    Ok(ShowResponse {
        status: Status::Ok,
        excuse_file: paths::relative(cwd, &excuse_path),
        entries,
        matching: matching.len(),
        pages: options.pages,
    })
}

#[cfg(test)]
mod tests;
