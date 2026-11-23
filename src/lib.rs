pub mod add;
pub mod add_text;
mod atomic_write;
pub mod check;
pub mod check_text;
pub mod cli;
pub mod coverage_comparison;
pub mod coverage_format;
pub mod coverage_lcov;
pub mod coverage_model;
pub mod coverage_report;
pub mod entry_checks;
pub mod error;
pub mod error_text;
pub mod excuse_document;
pub mod excuse_entry;
pub mod excuse_formatter;
pub mod excuse_frontmatter;
pub mod excuse_hasher;
pub mod excuse_parser;
pub mod exit_codes;
pub mod paths;
pub mod rm;
pub mod rm_text;
pub mod warning;

#[cfg(test)]
mod test_support;
