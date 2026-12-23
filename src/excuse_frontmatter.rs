use std::iter::Peekable;

use thiserror::Error;

use crate::coverage_format::CoverageFormat;
use toml::de::DeTable;
use toml::{Table, Value};
use toml_parser::Source;
use toml_parser::lexer::Lexer;

pub(crate) const SUPPORTED_VERSION: u32 = 2;
pub(crate) const DEFAULT_MAX_COVERAGE_PROBLEMS_SHOWN: u32 = 100;
pub(crate) const DEFAULT_MAX_ENTRY_PROBLEMS_SHOWN: u32 = 5;

const BOM: char = '\u{feff}';
const DELIMITER: &str = "+++";
const DELIMITER_LINES: u32 = 2;

const KEY_VERSION: &str = "version";
const KEY_FORMAT: &str = "format";
const KEY_REPORT: &str = "report";
const KEY_COVERAGE_COMMAND: &str = "coverage_command";
const KEY_MAX_COVERAGE_PROBLEMS_SHOWN: &str = "max_coverage_problems_shown";
const KEY_MAX_ENTRY_PROBLEMS_SHOWN: &str = "max_entry_problems_shown";
const KNOWN_KEYS: [&str; 6] = [
    KEY_VERSION,
    KEY_FORMAT,
    KEY_REPORT,
    KEY_COVERAGE_COMMAND,
    KEY_MAX_COVERAGE_PROBLEMS_SHOWN,
    KEY_MAX_ENTRY_PROBLEMS_SHOWN,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Config {
    pub(crate) version: u32,
    pub(crate) format: Option<CoverageFormat>,
    pub(crate) report: Option<String>,
    pub(crate) coverage_command: Option<String>,
    pub(crate) max_coverage_problems_shown: u32,
    pub(crate) max_entry_problems_shown: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Frontmatter {
    pub(crate) raw: String,
    pub(crate) config: Config,
    pub(crate) unknown_keys: Vec<String>,
    pub(crate) line_count: u32,
}

#[derive(Error, Debug)]
pub enum FrontmatterError {
    #[error("the file does not start with a `+++` frontmatter")]
    Missing,
    #[error("the frontmatter is not closed by a `+++` line")]
    Unclosed,
    #[error("invalid TOML in the frontmatter: {0}")]
    InvalidToml(String),
    #[error("the frontmatter has no `version`")]
    MissingVersion,
    #[error("invalid `version` in the frontmatter")]
    InvalidVersion,
    #[error("version {0} is not supported, upgrade excuse")]
    UnsupportedVersion(i64),
    #[error("invalid value for `{0}` in the frontmatter")]
    InvalidValue(String),
    #[error(
        "unknown coverage format {0:?} in the frontmatter, supported formats: {supported}",
        supported = CoverageFormat::names().join(", ")
    )]
    UnknownFormat(String),
}

pub(crate) fn parse_frontmatter(text: &str) -> Result<(Frontmatter, &str), FrontmatterError> {
    let text = text.strip_prefix(BOM).unwrap_or(text);

    let opening = text.split_inclusive('\n').next().unwrap_or("");
    if !is_delimiter(opening) {
        return Err(FrontmatterError::Missing);
    }

    let after_opening = &text[opening.len()..];
    let (block_end, body_start) =
        find_closing_delimiter(after_opening).ok_or(FrontmatterError::Unclosed)?;

    let raw = after_opening[..block_end].replace("\r\n", "\n");
    let body = &after_opening[body_start..];

    let table = raw
        .parse::<Table>()
        .map_err(|err| FrontmatterError::InvalidToml(err.message().to_string()))?;

    let config = read_config(&table)?;
    let unknown_keys = table
        .keys()
        .filter(|key| !KNOWN_KEYS.contains(&key.as_str()))
        .cloned()
        .collect();
    let line_count = DELIMITER_LINES + raw.matches('\n').count() as u32;

    let frontmatter = Frontmatter {
        raw,
        config,
        unknown_keys,
        line_count,
    };

    Ok((frontmatter, body))
}

pub(crate) fn format_frontmatter(frontmatter: &Frontmatter) -> String {
    let mut raw = frontmatter.raw.clone();
    if frontmatter.config.version < SUPPORTED_VERSION {
        let table = DeTable::parse(&frontmatter.raw).expect("the block was parsed when read");
        let version = &table.get_ref()[KEY_VERSION];
        raw.replace_range(version.span(), &SUPPORTED_VERSION.to_string());
    }
    format!("{DELIMITER}\n{raw}{DELIMITER}\n")
}

fn is_delimiter(line: &str) -> bool {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    line.trim_end_matches([' ', '\t']) == DELIMITER
}

fn find_closing_delimiter(text: &str) -> Option<(usize, usize)> {
    let mut tokens = Source::new(text).lex().peekable();
    let mut offset = 0;

    for line in text.split_inclusive('\n') {
        if is_delimiter(line) && !is_inside_token(&mut tokens, offset) {
            return Some((offset, offset + line.len()));
        }
        offset += line.len();
    }

    None
}

fn is_inside_token(tokens: &mut Peekable<Lexer<'_>>, offset: usize) -> bool {
    while tokens
        .next_if(|token| token.span().end() <= offset)
        .is_some()
    {}
    tokens
        .peek()
        .is_some_and(|token| token.span().start() < offset)
}

fn read_config(table: &Table) -> Result<Config, FrontmatterError> {
    let version = read_version(table)?;

    Ok(Config {
        version,
        format: read_format(table)?,
        report: read_non_empty_string(table, KEY_REPORT)?,
        coverage_command: read_command(table, KEY_COVERAGE_COMMAND)?,
        max_coverage_problems_shown: read_limit(
            table,
            KEY_MAX_COVERAGE_PROBLEMS_SHOWN,
            DEFAULT_MAX_COVERAGE_PROBLEMS_SHOWN,
        )?,
        max_entry_problems_shown: read_limit(
            table,
            KEY_MAX_ENTRY_PROBLEMS_SHOWN,
            DEFAULT_MAX_ENTRY_PROBLEMS_SHOWN,
        )?,
    })
}

fn read_version(table: &Table) -> Result<u32, FrontmatterError> {
    let supported = i64::from(SUPPORTED_VERSION);

    match table.get(KEY_VERSION) {
        None => Err(FrontmatterError::MissingVersion),
        Some(Value::Integer(version)) if *version > supported => {
            Err(FrontmatterError::UnsupportedVersion(*version))
        }
        Some(Value::Integer(version)) if *version >= 1 => Ok(*version as u32),
        Some(_) => Err(FrontmatterError::InvalidVersion),
    }
}

fn read_string(table: &Table, key: &str) -> Result<Option<String>, FrontmatterError> {
    match table.get(key) {
        None => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(invalid_value(key)),
    }
}

fn read_format(table: &Table) -> Result<Option<CoverageFormat>, FrontmatterError> {
    match read_string(table, KEY_FORMAT)? {
        None => Ok(None),
        Some(name) => CoverageFormat::from_name(&name)
            .map(Some)
            .ok_or(FrontmatterError::UnknownFormat(name)),
    }
}

fn read_command(table: &Table, key: &str) -> Result<Option<String>, FrontmatterError> {
    match read_non_empty_string(table, key)? {
        Some(value) if value.contains('\0') => Err(invalid_value(key)),
        value => Ok(value),
    }
}

fn read_non_empty_string(table: &Table, key: &str) -> Result<Option<String>, FrontmatterError> {
    match read_string(table, key)? {
        Some(value) if value.is_empty() => Err(invalid_value(key)),
        value => Ok(value),
    }
}

fn read_limit(table: &Table, key: &str, default: u32) -> Result<u32, FrontmatterError> {
    match table.get(key) {
        None => Ok(default),
        Some(Value::Integer(value)) => u32::try_from(*value).map_err(|_| invalid_value(key)),
        Some(_) => Err(invalid_value(key)),
    }
}

fn invalid_value(key: &str) -> FrontmatterError {
    FrontmatterError::InvalidValue(key.to_string())
}

#[cfg(test)]
mod tests;
