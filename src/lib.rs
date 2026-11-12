pub mod coverage_format;
pub mod excuse_entry;
pub mod excuse_formatter;
pub mod excuse_frontmatter;
pub mod excuse_hasher;
pub mod excuse_parser;

// Calls items that no production code uses yet, to silence dead-code warnings.
// Remove each call once production code uses the item, and the function once empty.
pub fn use_unused_functions() {
    if let Ok((frontmatter, _)) = excuse_frontmatter::parse_frontmatter("+++\nversion = 1\n+++\n") {
        let _ = excuse_frontmatter::format_frontmatter(&frontmatter);
    }
    let _ = excuse_hasher::from_bytes(b"a").hash_range((1, 1));
    if let Ok(excuse_entry::Line::Entry(entry)) = excuse_entry::parse_line("a.ex:1 a1b2c3d4e5f6 r")
    {
        let _ = excuse_entry::format_entry(&entry);
    }
}
