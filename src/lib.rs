pub mod coverage_format;
pub mod excuse_document;
pub mod excuse_entry;
pub mod excuse_formatter;
pub mod excuse_frontmatter;
pub mod excuse_hasher;
pub mod excuse_parser;

// Calls items that no production code uses yet, to silence dead-code warnings.
// Remove each call once production code uses the item, and the function once empty.
pub fn use_unused_functions() {
    if let Ok(document) = excuse_document::parse_document(b"+++\nversion = 1\n+++\n") {
        let _ = excuse_document::format_document(&document);
    }
    let _ = excuse_hasher::from_bytes(b"a").hash_range((1, 1));
}
