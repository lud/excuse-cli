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
pub mod warning;

#[cfg(test)]
mod test_support;

// Calls items that no production code uses yet, to silence dead-code warnings.
// Remove each call once production code uses the item, and the function once empty.
pub fn use_unused_functions() {
    if let Ok(document) = excuse_document::parse_document(b"+++\nversion = 1\n+++\n") {
        let _ = excuse_document::format_document(&document);
    }
    let _ = atomic_write::write_if_changed("", b"");
    let coverage = coverage_model::Coverage::new();
    let _ = coverage.line_state("a", 1);
}
