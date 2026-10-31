use thiserror::Error;
use winnow::Parser;
use winnow::ascii::digit1;
use winnow::combinator::{alt, delimited, opt, preceded, repeat, terminated};
use winnow::token::{one_of, take_till, take_while};

#[derive(Error, Debug)]
pub enum ParseError {
    #[error("invalid block reference")]
    InvalidBlockRef(String),
    #[error("invalid line range")]
    InvalidRange(String),
    #[error("invalid line number")]
    InvalidLineNo(String),
}

pub(crate) fn parse_raw_block_ref(raw: &str) -> Result<(String, u32, u32), ParseError> {
    let (path, raw_lines) =
        split_block_ref(raw).ok_or_else(|| ParseError::InvalidBlockRef(raw.to_string()))?;

    let (start, finish) = lines
        .parse(raw_lines)
        .map_err(|_| ParseError::InvalidLineNo(raw.to_string()))?;

    if start > finish {
        return Err(ParseError::InvalidRange(raw.to_string()));
    }

    Ok((path, start, finish))
}

fn split_block_ref(raw: &str) -> Option<(String, &str)> {
    if raw.starts_with('"') {
        quoted_block_ref.parse(raw).ok()
    } else {
        split_unquoted_block_ref(raw)
    }
}

fn split_unquoted_block_ref(raw: &str) -> Option<(String, &str)> {
    let (path, raw_lines) = raw.rsplit_once(':')?;

    if path.is_empty() || path.contains(":\"") {
        return None;
    }

    Some((path.to_string(), raw_lines))
}

fn quoted_block_ref<'i>(input: &mut &'i str) -> winnow::Result<(String, &'i str)> {
    (terminated(quoted_path, ':'), take_till(0.., ':')).parse_next(input)
}

fn quoted_path(input: &mut &str) -> winnow::Result<String> {
    delimited(
        '"',
        repeat(0.., alt((one_of(is_literal_path_char), escaped_char))),
        '"',
    )
    .verify(|path: &String| !path.is_empty())
    .parse_next(input)
}

fn is_literal_path_char(c: char) -> bool {
    c != '"' && c != '\\' && (c == '\t' || !c.is_ascii_control())
}

fn escaped_char(input: &mut &str) -> winnow::Result<char> {
    preceded(
        '\\',
        alt((
            'b'.value('\u{8}'),
            't'.value('\t'),
            'n'.value('\n'),
            'f'.value('\u{c}'),
            'r'.value('\r'),
            '"'.value('"'),
            '\\'.value('\\'),
            preceded('u', unicode_scalar(4)),
            preceded('U', unicode_scalar(8)),
        )),
    )
    .parse_next(input)
}

fn unicode_scalar<'i>(
    hex_digits: usize,
) -> impl Parser<&'i str, char, winnow::error::ContextError> {
    take_while(hex_digits, |c: char| c.is_ascii_hexdigit())
        .try_map(|hex| u32::from_str_radix(hex, 16))
        .verify_map(char::from_u32)
}

fn lines(input: &mut &str) -> winnow::Result<(u32, u32)> {
    (line_no, opt(preceded('-', line_no)))
        .map(|(start, finish)| (start, finish.unwrap_or(start)))
        .parse_next(input)
}

fn line_no(input: &mut &str) -> winnow::Result<u32> {
    preceded(opt('+'), digit1)
        .try_map(str::parse::<u32>)
        .verify(|n| *n > 0)
        .parse_next(input)
}

#[cfg(test)]
mod tests;
