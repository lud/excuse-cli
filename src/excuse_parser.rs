use thiserror::Error;

#[derive(Error, Debug)]
pub enum ParseError {
    #[error("invalid block reference")]
    InvalidBlockRef(String),
    #[error("invalid line range")]
    InvalidRange(String),
    #[error("invalid line number")]
    InvalidLineNo(String),
}

fn parse_raw_block_ref(raw: &str) -> Result<(String, u32, u32), ParseError> {
    println!("raw: {:?}", raw);
    let (path, raw_range) = raw
        .rsplit_once(":")
        .ok_or_else(|| ParseError::InvalidBlockRef(raw.to_string()))?;

    let (start, finish) = parse_range(raw_range)?;

    if start > finish {
        return Err(ParseError::InvalidBlockRef(raw.to_string()));
    }

    Ok((path.to_string(), start, finish))
}

fn parse_range(raw: &str) -> Result<(u32, u32), ParseError> {
    let parts = raw.split_once("-");
    match parts {
        None => parse_single_line(raw).map(|v| (v, v)),

        Some((raw_start, raw_finish)) => {
            let start = parse_single_line(raw_start)?;
            let finish = parse_single_line(raw_finish)?;
            Ok((start, finish))
        }
    }
}

fn parse_single_line(raw: &str) -> Result<u32, ParseError> {
    raw.parse()
        .map_err(|_| ParseError::InvalidLineNo(raw.to_string()))
}

#[cfg(test)]
mod tests;
