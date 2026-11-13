use thiserror::Error;

use crate::coverage_model::ReportFile;

#[derive(Error, Debug, PartialEq, Eq)]
pub enum LcovError {
    #[error("line {line}: invalid DA record")]
    InvalidLineRecord { line: u32 },
    #[error("line {line}: DA record for line 0")]
    LineZero { line: u32 },
    #[error("line {line}: SF record without a path")]
    EmptySourcePath { line: u32 },
    #[error("line {line}: SF path is not valid UTF-8")]
    SourcePathNotUtf8 { line: u32 },
    #[error("line {line}: DA record outside a section")]
    LineRecordOutsideSection { line: u32 },
    #[error("line {line}: end_of_record outside a section")]
    EndOutsideSection { line: u32 },
    #[error("line {line}: SF record inside the section opened at line {opened_at}")]
    SectionInsideSection { line: u32, opened_at: u32 },
    #[error("the section opened at line {opened_at} is not closed")]
    UnclosedSection { opened_at: u32 },
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

struct OpenSection {
    opened_at: u32,
    file: ReportFile,
}

pub(crate) fn parse_lcov(bytes: &[u8]) -> Result<Vec<ReportFile>, LcovError> {
    let bytes = bytes.strip_prefix(BOM).unwrap_or(bytes);
    let mut files = Vec::new();
    let mut open: Option<OpenSection> = None;

    for (index, raw) in bytes.split(|&byte| byte == b'\n').enumerate() {
        let line = index as u32 + 1;
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        let record = raw.trim_ascii_start();

        if let Some(path) = record.strip_prefix(b"SF:") {
            if let Some(section) = &open {
                return Err(LcovError::SectionInsideSection {
                    line,
                    opened_at: section.opened_at,
                });
            }
            open = Some(OpenSection {
                opened_at: line,
                file: ReportFile {
                    path: source_path(path, line)?,
                    lines: Vec::new(),
                },
            });
        } else if let Some(fields) = record.strip_prefix(b"DA:") {
            let Some(section) = &mut open else {
                return Err(LcovError::LineRecordOutsideSection { line });
            };
            section
                .file
                .lines
                .push(line_record(fields.trim_ascii_end(), line)?);
        } else if record.trim_ascii_end() == b"end_of_record" {
            let Some(section) = open.take() else {
                return Err(LcovError::EndOutsideSection { line });
            };
            files.push(section.file);
        }
    }

    match open {
        Some(section) => Err(LcovError::UnclosedSection {
            opened_at: section.opened_at,
        }),
        None => Ok(files),
    }
}

fn source_path(path: &[u8], line: u32) -> Result<String, LcovError> {
    if path.is_empty() {
        return Err(LcovError::EmptySourcePath { line });
    }
    String::from_utf8(path.to_vec()).map_err(|_| LcovError::SourcePathNotUtf8 { line })
}

fn line_record(fields: &[u8], line: u32) -> Result<(u32, bool), LcovError> {
    let invalid = || LcovError::InvalidLineRecord { line };
    let mut parts = fields.split(|&byte| byte == b',');
    let number = parts
        .next()
        .filter(|part| is_digits(part))
        .ok_or_else(invalid)?;
    let hits = parts
        .next()
        .filter(|part| is_digits(part))
        .ok_or_else(invalid)?;

    let zeros = number.iter().take_while(|&&digit| digit == b'0').count();
    let number = &number[zeros..];
    if number.is_empty() {
        return Err(LcovError::LineZero { line });
    }
    let number = std::str::from_utf8(number)
        .ok()
        .and_then(|digits| digits.parse::<u32>().ok())
        .ok_or_else(invalid)?;

    Ok((number, hits.iter().any(|&digit| digit != b'0')))
}

fn is_digits(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests;
