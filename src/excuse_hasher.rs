use thiserror::Error;
pub(crate) struct LineSet(Vec<Vec<u8>>);

#[derive(Error, Debug)]
pub enum RangeError {
    #[error("range out of bounds: {0:?}")]
    OutOfBoundsRange((u32, u32)),
}

pub(crate) fn from_bytes(bytes: &[u8]) -> LineSet {
    todo!()
}

impl LineSet {
    fn hash_range(&self, range: (u32, u32)) -> Result<String, RangeError> {
        todo!()
    }
}

#[cfg(test)]
mod tests;
