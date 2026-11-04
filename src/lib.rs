pub mod excuse_formatter;
pub mod excuse_hasher;
pub mod excuse_parser;

// TODO: remove once the core calls the parser and the formatter.
pub fn use_unused_functions() {
    let _ = excuse_parser::parse_raw_block_ref("a.ex:1");
    let _ = excuse_formatter::format_path("a.ex", (1, 1));
}
