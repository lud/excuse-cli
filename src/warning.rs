use thiserror::Error;

#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    #[error("unknown key `{key}` in the frontmatter of the excuse file")]
    UnknownFrontmatterKey { key: String },
}
