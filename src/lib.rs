pub mod excuse_formatter;
pub mod excuse_hasher;
pub mod excuse_parser;

// Calls items that no production code uses yet, to silence dead-code warnings.
// Remove each call once production code uses the item, and the function once empty.
pub fn use_unused_functions() {
    let _ = excuse_parser::parse_raw_block_ref("a.ex:1");
    let _ = excuse_formatter::format_path("a.ex", (1, 1));
    let _ = excuse_hasher::from_bytes(b"a").hash_range((1, 1));
}
