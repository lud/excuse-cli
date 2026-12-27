use thiserror::Error;
use xxhash_rust::xxh3::xxh3_64;

pub(crate) struct LineSet(Vec<Vec<u8>>);

#[derive(Error, Debug)]
pub enum RangeError {
    #[error("range out of bounds: {0:?}")]
    OutOfBoundsRange((u32, u32)),
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

pub(crate) fn from_bytes(bytes: &[u8]) -> LineSet {
    let bytes = bytes.strip_prefix(BOM).unwrap_or(bytes);

    if bytes.is_empty() {
        return LineSet(Vec::new());
    }

    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let lines = bytes
        .split(|&byte| byte == b'\n')
        .map(|line| line.trim_ascii_end().to_vec())
        .collect();

    LineSet(lines)
}

fn format_hash(hash: u64) -> String {
    format!("{hash:016x}")[..12].to_string()
}

impl LineSet {
    pub(crate) fn line_count(&self) -> u32 {
        u32::try_from(self.0.len()).unwrap_or(u32::MAX)
    }

    // The lines as they are hashed, each ended by a line feed.
    pub(crate) fn normalized(&self) -> Vec<u8> {
        self.0
            .iter()
            .flat_map(|line| line.iter().copied().chain([b'\n']))
            .collect()
    }

    pub(crate) fn hash_range(&self, range: (u32, u32)) -> Result<String, RangeError> {
        let lines = self
            .lines_in(range)
            .ok_or(RangeError::OutOfBoundsRange(range))?;
        Ok(format_hash(xxh3_64(&lines.join(&b'\n'))))
    }

    pub(crate) fn window_hashes(&self, len: u32) -> impl Iterator<Item = String> + '_ {
        let count = self.line_count();
        let windows = if len == 0 || len > count {
            0
        } else {
            count - len + 1
        };
        let joined = self.0.join(&b'\n');
        let mut starts = Vec::with_capacity(self.0.len() + 1);
        let mut offset = 0;
        for line in &self.0 {
            starts.push(offset);
            offset += line.len() + 1;
        }
        starts.push(offset);
        (1..=windows).map(move |first| {
            let from = starts[(first - 1) as usize];
            let to = starts[(first - 1 + len) as usize] - 1;
            format_hash(xxh3_64(&joined[from..to]))
        })
    }

    pub(crate) fn text_of(&self, number: u32) -> String {
        let line = usize::try_from(number)
            .ok()
            .and_then(|number| number.checked_sub(1))
            .and_then(|index| self.0.get(index));
        line.map(|line| String::from_utf8_lossy(line).into_owned())
            .unwrap_or_default()
    }

    pub(crate) fn is_blank_range(&self, range: (u32, u32)) -> bool {
        self.lines_in(range)
            .is_some_and(|lines| lines.iter().all(|line| line.is_empty()))
    }

    fn lines_in(&self, (start, end): (u32, u32)) -> Option<&[Vec<u8>]> {
        let start = usize::try_from(start).ok()?;
        let end = usize::try_from(end).ok()?;
        if start == 0 || end < start {
            return None;
        }
        self.0.get(start - 1..end)
    }
}

#[cfg(test)]
mod tests;
