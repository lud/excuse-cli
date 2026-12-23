use super::*;
use crate::excuse_document::{
    CommentedEntry, Document, DocumentError, format_document, parse_document,
};
use crate::excuse_parser::ParseError;

const H: &str = "a1b2c3d4e5f6";

fn entry(path: &str, range: (u32, u32), hash: &str, reason: &str) -> Entry {
    match Entry::new(path, range, hash, reason) {
        Ok(entry) => entry,
        Err(err) => panic!("expected {path:?} {range:?} {hash:?} {reason:?} to build, got {err:?}"),
    }
}

fn new_error(path: &str, range: (u32, u32), hash: &str, reason: &str) -> EntryError {
    match Entry::new(path, range, hash, reason) {
        Err(err) => err,
        Ok(entry) => {
            panic!("expected {path:?} {range:?} {hash:?} {reason:?} to fail, got {entry:?}")
        }
    }
}

const FM: &str = "+++\nversion = 2\n+++\n";

fn parse(body: &str) -> Result<Document, DocumentError> {
    parse_document(format!("{FM}{body}").as_bytes())
}

fn parse_entry(line: &str) -> Entry {
    match parse(line) {
        Ok(document) if document.entries.len() == 1 => {
            assert!(document.trailing_comments.is_empty(), "line {line:?}");
            assert!(document.entries[0].comments.is_empty(), "line {line:?}");
            document.entries[0].entry.clone()
        }
        other => panic!("expected {line:?} to parse as an entry, got {other:?}"),
    }
}

fn parse_error(line: &str) -> EntryError {
    match parse(line) {
        Err(DocumentError::InvalidLines(mut errors)) if errors.len() == 1 => errors.remove(0).error,
        other => panic!("expected {line:?} to have one error, got {other:?}"),
    }
}

// The file holding this entry alone, without its frontmatter.
fn written(entry: &Entry) -> String {
    let mut document = parse("").expect("an empty document");
    document.entries.push(CommentedEntry {
        line: None,
        comments: Vec::new(),
        entry: entry.clone(),
    });
    let text = format_document(&document);
    text.strip_prefix(FM)
        .unwrap_or_else(|| panic!("expected the frontmatter first, got {text:?}"))
        .to_string()
}

fn assert_entry(line: &str, path: &str, range: (u32, u32), reason: &str) {
    assert_eq!(
        parse_entry(line),
        entry(path, range, H, reason),
        "line {line:?}"
    );
}

fn assert_comment(line: &str, text: &str) {
    match parse(line) {
        Ok(document) => {
            assert!(document.entries.is_empty(), "line {line:?}");
            assert_eq!(document.trailing_comments, [text], "line {line:?}");
        }
        other => panic!("expected {line:?} to parse as a comment, got {other:?}"),
    }
}

fn assert_blank(line: &str) {
    match parse(line) {
        Ok(document) => {
            assert!(document.entries.is_empty(), "line {line:?}");
            assert!(document.trailing_comments.is_empty(), "line {line:?}");
        }
        other => panic!("expected {line:?} to parse as blank, got {other:?}"),
    }
}

fn assert_invalid_range(line: &str) {
    match parse_error(line) {
        EntryError::InvalidRange(_) => {}
        other => panic!("expected {line:?} to have an invalid range, got {other:?}"),
    }
}

fn assert_path_needs_quotes(line: &str, path: &str) {
    match parse_error(line) {
        EntryError::PathNeedsQuotes(reported) => assert_eq!(reported, path, "line {line:?}"),
        other => panic!("expected {line:?} to need quotes around {path:?}, got {other:?}"),
    }
}

fn assert_missing_range(line: &str) {
    match parse_error(line) {
        EntryError::MissingRange => {}
        other => panic!("expected {line:?} to miss its range, got {other:?}"),
    }
}

fn assert_missing_path(line: &str) {
    match parse_error(line) {
        EntryError::MissingPath => {}
        other => panic!("expected {line:?} to miss its path, got {other:?}"),
    }
}

fn assert_missing_hash(line: &str) {
    match parse_error(line) {
        EntryError::MissingHash => {}
        other => panic!("expected {line:?} to miss its hash, got {other:?}"),
    }
}

fn assert_invalid_hash(line: &str, hash: &str) {
    match parse_error(line) {
        EntryError::InvalidHash(reported) => assert_eq!(reported, hash, "line {line:?}"),
        other => panic!("expected {line:?} to have the invalid hash {hash:?}, got {other:?}"),
    }
}

fn assert_missing_reason(line: &str) {
    match parse_error(line) {
        EntryError::MissingReason => {}
        other => panic!("expected {line:?} to miss its reason, got {other:?}"),
    }
}

mod blank_lines {
    use super::*;

    #[test]
    fn empty_line() {
        assert_blank("");
    }

    #[test]
    fn spaces_and_tabs_only() {
        assert_blank(" ");
        assert_blank("    ");
        assert_blank("\t");
        assert_blank(" \t  \t");
    }

    #[test]
    fn other_whitespace_is_not_blank() {
        assert_path_needs_quotes("\u{a0}", "\u{a0}");
        assert_path_needs_quotes("\u{3000}", "\u{3000}");
        assert_path_needs_quotes("\u{c}", "\u{c}");
    }
}

mod comments {
    use super::*;

    #[test]
    fn hash_sign_alone() {
        assert_comment("#", "#");
    }

    #[test]
    fn comment_text() {
        assert_comment("# Some text", "# Some text");
        assert_comment("#text", "#text");
        assert_comment("## Title", "## Title");
    }

    #[test]
    fn indentation_is_dropped() {
        assert_comment("  # text", "# text");
        assert_comment("\t# text", "# text");
        assert_comment(" \t \t# text", "# text");
    }

    #[test]
    fn trailing_whitespace_is_kept() {
        assert_comment("# text  ", "# text  ");
        assert_comment("# text\t", "# text\t");
        assert_comment("#  ", "#  ");
        assert_comment("  #  ", "#  ");
    }

    #[test]
    fn inner_whitespace_is_kept() {
        assert_comment("#  a \t b", "#  a \t b");
    }

    #[test]
    fn comment_that_looks_like_an_entry() {
        assert_comment(
            "#lib/a.ex:3 a1b2c3d4e5f6 Some reason",
            "#lib/a.ex:3 a1b2c3d4e5f6 Some reason",
        );
        assert_comment(
            "# lib/a.ex:3 a1b2c3d4e5f6 Some reason",
            "# lib/a.ex:3 a1b2c3d4e5f6 Some reason",
        );
    }

    #[test]
    fn unicode_comment() {
        assert_comment("# café 日本語 😀", "# café 日本語 😀");
    }

    #[test]
    fn non_breaking_space_before_the_hash_sign_is_not_indentation() {
        assert_invalid_range("\u{a0}# text");
    }
}

mod entries {
    use super::*;

    #[test]
    fn single_line_entry() {
        assert_entry(
            "lib/a.ex:3 a1b2c3d4e5f6 Some reason",
            "lib/a.ex",
            (3, 3),
            "Some reason",
        );
    }

    #[test]
    fn line_range_entry() {
        assert_entry(
            "lib/a.ex:10-14 a1b2c3d4e5f6 Some reason",
            "lib/a.ex",
            (10, 14),
            "Some reason",
        );
    }

    #[test]
    fn quoted_path() {
        assert_entry(
            r#""docs/my file.ex":42 a1b2c3d4e5f6 Some reason"#,
            "docs/my file.ex",
            (42, 42),
            "Some reason",
        );
    }

    #[test]
    fn line_numbers_with_sign_and_leading_zeros() {
        assert_entry("a.ex:+012 a1b2c3d4e5f6 r", "a.ex", (12, 12), "r");
        assert_entry("a.ex:003-0004 a1b2c3d4e5f6 r", "a.ex", (3, 4), "r");
    }

    #[test]
    fn unicode_path() {
        assert_entry(
            "lib/café/日本.ex:3 a1b2c3d4e5f6 r",
            "lib/café/日本.ex",
            (3, 3),
            "r",
        );
    }

    #[test]
    fn hash_with_only_digits_or_only_letters() {
        assert_eq!(parse_entry("a.ex:3 012345678901 r").hash(), "012345678901");
        assert_eq!(parse_entry("a.ex:3 abcdefabcdef r").hash(), "abcdefabcdef");
    }

    #[test]
    fn single_character_reason() {
        assert_entry("a.ex:3 a1b2c3d4e5f6 x", "a.ex", (3, 3), "x");
    }

    #[test]
    fn reason_inner_whitespace_is_kept() {
        assert_entry("a.ex:3 a1b2c3d4e5f6 a  b \t c", "a.ex", (3, 3), "a  b \t c");
    }

    #[test]
    fn reason_with_hash_sign_is_not_a_comment() {
        assert_entry("a.ex:3 a1b2c3d4e5f6 See #12", "a.ex", (3, 3), "See #12");
        assert_entry(
            "a.ex:3 a1b2c3d4e5f6 # not a comment",
            "a.ex",
            (3, 3),
            "# not a comment",
        );
    }

    #[test]
    fn reason_with_special_characters() {
        assert_entry(
            r#"a.ex:3 a1b2c3d4e5f6 "quoted" a:b \ back"#,
            "a.ex",
            (3, 3),
            r#""quoted" a:b \ back"#,
        );
        assert_entry(
            "a.ex:3 a1b2c3d4e5f6 café 日本語 😀",
            "a.ex",
            (3, 3),
            "café 日本語 😀",
        );
    }

    #[test]
    fn reason_that_looks_like_fields() {
        assert_entry(
            "a.ex:3 a1b2c3d4e5f6 b.ex:4 0123456789ab",
            "a.ex",
            (3, 3),
            "b.ex:4 0123456789ab",
        );
    }
}

mod field_separators {
    use super::*;

    #[test]
    fn leading_spaces_and_tabs_are_dropped() {
        assert_entry("   a.ex:3 a1b2c3d4e5f6 r", "a.ex", (3, 3), "r");
        assert_entry("\ta.ex:3 a1b2c3d4e5f6 r", "a.ex", (3, 3), "r");
        assert_entry(" \t a.ex:3 a1b2c3d4e5f6 r", "a.ex", (3, 3), "r");
    }

    #[test]
    fn several_spaces_between_fields() {
        assert_entry("a.ex:3    a1b2c3d4e5f6     r", "a.ex", (3, 3), "r");
    }

    #[test]
    fn tabs_between_fields() {
        assert_entry("a.ex:3\ta1b2c3d4e5f6\tr", "a.ex", (3, 3), "r");
        assert_entry("a.ex:3\t\ta1b2c3d4e5f6\t\tr", "a.ex", (3, 3), "r");
    }

    #[test]
    fn mixed_spaces_and_tabs_between_fields() {
        assert_entry("a.ex:3 \t a1b2c3d4e5f6\t \tr", "a.ex", (3, 3), "r");
    }

    #[test]
    fn reason_is_trimmed() {
        assert_entry("a.ex:3 a1b2c3d4e5f6 r   ", "a.ex", (3, 3), "r");
        assert_entry("a.ex:3 a1b2c3d4e5f6 r\t \t", "a.ex", (3, 3), "r");
    }

    #[test]
    fn reason_is_trimmed_of_unicode_whitespace() {
        assert_entry("a.ex:3 a1b2c3d4e5f6 r\u{a0}", "a.ex", (3, 3), "r");
        assert_entry("a.ex:3 a1b2c3d4e5f6 r\u{3000}", "a.ex", (3, 3), "r");
        assert_entry("a.ex:3 a1b2c3d4e5f6 \u{a0}r", "a.ex", (3, 3), "r");
    }

    #[test]
    fn other_whitespace_does_not_separate_range_and_hash() {
        assert_invalid_range("a.ex:3\u{a0}a1b2c3d4e5f6 r");
        assert_invalid_range("a.ex:3\u{3000}a1b2c3d4e5f6 r");
        assert_invalid_range("a.ex:3\u{c}a1b2c3d4e5f6 r");
        assert_invalid_range("a.ex:3\u{b}a1b2c3d4e5f6 r");
    }

    #[test]
    fn other_whitespace_does_not_separate_hash_and_reason() {
        assert_invalid_hash("a.ex:3 a1b2c3d4e5f6\u{a0}r", "a1b2c3d4e5f6\u{a0}r");
        assert_invalid_hash("a.ex:3 a1b2c3d4e5f6\u{c}r", "a1b2c3d4e5f6\u{c}r");
    }

    #[test]
    fn spaces_inside_a_quoted_path_do_not_separate_fields() {
        assert_entry(
            r#""my  dir/a b.ex":3 a1b2c3d4e5f6 r"#,
            "my  dir/a b.ex",
            (3, 3),
            "r",
        );
        assert_entry(r#"" a.ex ":3 a1b2c3d4e5f6 r"#, " a.ex ", (3, 3), "r");
    }

    #[test]
    fn literal_tab_inside_a_quoted_path_does_not_separate_fields() {
        assert_entry("\"a\tb.ex\":3 a1b2c3d4e5f6 r", "a\tb.ex", (3, 3), "r");
    }

    #[test]
    fn escaped_quote_does_not_close_the_quoted_path() {
        assert_entry(r#""a\" b.ex":3 a1b2c3d4e5f6 r"#, r#"a" b.ex"#, (3, 3), "r");
    }

    #[test]
    fn escaped_backslash_before_the_closing_quote() {
        assert_entry(r#""a b\\":3 a1b2c3d4e5f6 r"#, r"a b\", (3, 3), "r");
        assert_invalid_range(r#""a\\" b":3 a1b2c3d4e5f6 r"#);
    }

    #[test]
    fn spaces_and_tabs_between_path_and_lines() {
        assert_entry("a.ex :3 a1b2c3d4e5f6 r", "a.ex", (3, 3), "r");
        assert_entry("a.ex \t  :3-4 a1b2c3d4e5f6 r", "a.ex", (3, 4), "r");
        assert_entry(r#""a b.ex" :3 a1b2c3d4e5f6 r"#, "a b.ex", (3, 3), "r");
        assert_entry("\"a b.ex\"\t:3 a1b2c3d4e5f6 r", "a b.ex", (3, 3), "r");
    }

    #[test]
    fn other_whitespace_does_not_separate_path_and_lines() {
        assert_path_needs_quotes("a.ex\u{a0}:3 a1b2c3d4e5f6 r", "a.ex\u{a0}");
        assert_path_needs_quotes("a.ex\u{c}:3 a1b2c3d4e5f6 r", "a.ex\u{c}");
    }

    #[test]
    fn space_between_colon_and_line_number() {
        assert_invalid_range("a.ex: 3 a1b2c3d4e5f6 r");
        assert_invalid_range("a.ex : 3 a1b2c3d4e5f6 r");
    }

    #[test]
    fn quote_inside_the_field_does_not_open_a_quoted_path() {
        assert_invalid_range(r#"a"b c":3 a1b2c3d4e5f6 r"#);
        assert_invalid_range(r#"lib/"my file.ex":3 a1b2c3d4e5f6 r"#);
    }

    #[test]
    fn quoted_path_with_spaces_after_leading_whitespace() {
        assert_entry(
            " \t \"my file.ex\":3 a1b2c3d4e5f6 r",
            "my file.ex",
            (3, 3),
            "r",
        );
    }
}

mod range_errors {
    use super::*;

    #[test]
    fn missing_colon() {
        assert_invalid_range("lib/a.ex a1b2c3d4e5f6 r");
        assert_invalid_range(r#""my file.ex" a1b2c3d4e5f6 r"#);
    }

    #[test]
    fn missing_lines() {
        assert_invalid_range("lib/a.ex: a1b2c3d4e5f6 r");
        assert_invalid_range("lib/a.ex : a1b2c3d4e5f6 r");
    }

    #[test]
    fn path_and_colon_alone() {
        assert_invalid_range("lib/a.ex:");
        assert_invalid_range("lib/a.ex :");
        assert_invalid_range(r#""my file.ex":"#);
    }

    #[test]
    fn path_followed_by_a_comment_on_its_line() {
        assert_invalid_range("lib/a.ex # why");
        assert_invalid_range("lib/a.ex #why");
        assert_invalid_range(r#""my file.ex" # why"#);
    }

    #[test]
    fn path_followed_by_another_path_on_its_line() {
        assert_invalid_range("lib/a.ex lib/b.ex");
        assert_invalid_range("lib/a.ex lib/b.ex:3 a1b2c3d4e5f6 r");
    }

    #[test]
    fn path_alone() {
        assert_missing_range("lib/a.ex");
        assert_missing_range("  lib/a.ex \t ");
        assert_missing_range(r#""docs/my file.ex""#);
        assert_missing_range("lib/été.ex");
    }

    #[test]
    fn unusual_paths_alone() {
        assert_missing_range("+++");
        assert_missing_range("=======");
        assert_missing_range("a1b2c3d4e5f6");
        assert_missing_range("3");
        assert_missing_range("*");
    }

    #[test]
    fn lines_without_a_path() {
        assert_missing_path(":3 a1b2c3d4e5f6 r");
        assert_missing_path("  :3-4 a1b2c3d4e5f6 r");
        assert_missing_path("::3 a1b2c3d4e5f6 r");
    }

    #[test]
    fn missing_path_is_reported_before_other_fields() {
        assert_missing_path(":3");
        assert_missing_path(":3 xyz r");
        assert_missing_path(":3 a1b2c3d4e5f6");
        assert_missing_path(":0 a1b2c3d4e5f6 r");
        assert_missing_path(":");
    }

    #[test]
    fn line_zero() {
        assert_invalid_range("a.ex:0 a1b2c3d4e5f6 r");
        assert_invalid_range("a.ex:0-3 a1b2c3d4e5f6 r");
    }

    #[test]
    fn end_before_start() {
        assert_invalid_range("a.ex:5-3 a1b2c3d4e5f6 r");
    }

    #[test]
    fn invalid_line_number() {
        assert_invalid_range("a.ex:x a1b2c3d4e5f6 r");
        assert_invalid_range("a.ex:3- a1b2c3d4e5f6 r");
        assert_invalid_range("a.ex:3-4-5 a1b2c3d4e5f6 r");
    }

    #[test]
    fn range_glued_to_hash() {
        assert_invalid_range("a.ex:3a1b2c3d4e5f6 r");
    }

    #[test]
    fn unterminated_quoted_path() {
        assert_invalid_range(r#""a.ex:3 a1b2c3d4e5f6 r"#);
        assert_invalid_range(r#""a b.ex:3 a1b2c3d4e5f6 r"#);
        assert_invalid_range(r#"""#);
        assert_invalid_range(r#""a\"#);
    }

    #[test]
    fn empty_quoted_path() {
        assert_invalid_range(r#""":3 a1b2c3d4e5f6 r"#);
    }

    #[test]
    fn text_between_closing_quote_and_colon() {
        assert_invalid_range(r#""a"b.ex:3 a1b2c3d4e5f6 r"#);
    }

    #[test]
    fn quoted_path_that_is_not_the_whole_path() {
        assert_invalid_range(r#""a":"b":3 a1b2c3d4e5f6 r"#);
        assert_invalid_range(r#"a:"b":3 a1b2c3d4e5f6 r"#);
        assert_invalid_range(r#""a":3:4 a1b2c3d4e5f6 r"#);
    }

    #[test]
    fn invalid_escape_in_quoted_path() {
        assert_invalid_range(r#""a\e":3 a1b2c3d4e5f6 r"#);
        assert_invalid_range(r#""a\x41":3 a1b2c3d4e5f6 r"#);
    }

    #[test]
    fn range_errors_keep_the_parser_error() {
        assert!(matches!(
            parse_error("a.ex:0 a1b2c3d4e5f6 r"),
            EntryError::InvalidRange(ParseError::InvalidLineNo(_))
        ));
        assert!(matches!(
            parse_error("a.ex:5-3 a1b2c3d4e5f6 r"),
            EntryError::InvalidRange(ParseError::EndBeforeStart(_))
        ));
        assert!(matches!(
            parse_error("a.ex a1b2c3d4e5f6 r"),
            EntryError::InvalidRange(ParseError::Malformed(_))
        ));
        assert!(matches!(
            parse_error("a.ex # why"),
            EntryError::InvalidRange(ParseError::Malformed(_))
        ));
    }

    #[test]
    fn invalid_range_is_reported_before_other_fields() {
        assert_invalid_range("a.ex:0");
        assert_invalid_range("a.ex:0 xyz");
        assert_invalid_range("a.ex:0 a1b2c3d4e5f6");
    }
}

mod quoting {
    use super::*;

    #[test]
    fn unquoted_path_with_colon() {
        assert_path_needs_quotes("a:b.ex:3 a1b2c3d4e5f6 r", "a:b.ex");
        assert_path_needs_quotes("a.ex::3 a1b2c3d4e5f6 r", "a.ex:");
    }

    #[test]
    fn unquoted_path_with_double_quote() {
        assert_path_needs_quotes(r#"a"b.ex:3 a1b2c3d4e5f6 r"#, r#"a"b.ex"#);
        assert_path_needs_quotes(r#"a.ex":3 a1b2c3d4e5f6 r"#, r#"a.ex""#);
    }

    #[test]
    fn unquoted_path_with_backslash() {
        assert_path_needs_quotes(r"a\b.ex:3 a1b2c3d4e5f6 r", r"a\b.ex");
        assert_path_needs_quotes(r"C:\lib\a.ex:3 a1b2c3d4e5f6 r", r"C:\lib\a.ex");
    }

    #[test]
    fn unquoted_path_with_hash_sign() {
        assert_path_needs_quotes("lib/a#b.ex:3 a1b2c3d4e5f6 r", "lib/a#b.ex");
    }

    #[test]
    fn unquoted_path_with_unicode_whitespace() {
        assert_path_needs_quotes("a\u{a0}b.ex:3 a1b2c3d4e5f6 r", "a\u{a0}b.ex");
        assert_path_needs_quotes("a\u{3000}b.ex:3 a1b2c3d4e5f6 r", "a\u{3000}b.ex");
    }

    #[test]
    fn unquoted_path_with_control_characters() {
        assert_path_needs_quotes("a\u{1}b.ex:3 a1b2c3d4e5f6 r", "a\u{1}b.ex");
        assert_path_needs_quotes("a\u{7f}b.ex:3 a1b2c3d4e5f6 r", "a\u{7f}b.ex");
        assert_path_needs_quotes("a\u{b}b.ex:3 a1b2c3d4e5f6 r", "a\u{b}b.ex");
    }

    #[test]
    fn unquoted_path_alone_on_its_line() {
        assert_path_needs_quotes("lib/a#b.ex", "lib/a#b.ex");
        assert_path_needs_quotes(r"lib\a.ex", r"lib\a.ex");
        assert_path_needs_quotes("a\u{a0}b.ex", "a\u{a0}b.ex");
        assert_path_needs_quotes(r#"a"b.ex"#, r#"a"b.ex"#);
    }

    #[test]
    fn quoted_path_that_does_not_need_quotes_is_accepted() {
        assert_entry(r#""a.ex":3 a1b2c3d4e5f6 r"#, "a.ex", (3, 3), "r");
    }

    #[test]
    fn quoted_path_escapes_are_decoded() {
        assert_entry(r#""a\tb.ex":3 a1b2c3d4e5f6 r"#, "a\tb.ex", (3, 3), "r");
        assert_entry(r#""a\\b.ex":3 a1b2c3d4e5f6 r"#, r"a\b.ex", (3, 3), "r");
        assert_entry(r#""a\u0001b":3 a1b2c3d4e5f6 r"#, "a\u{1}b", (3, 3), "r");
        assert_entry(r#""a:b.ex":3 a1b2c3d4e5f6 r"#, "a:b.ex", (3, 3), "r");
        assert_entry(r##""#a.ex":3 a1b2c3d4e5f6 r"##, "#a.ex", (3, 3), "r");
    }
}

mod hash_errors {
    use super::*;

    #[test]
    fn missing_hash() {
        assert_missing_hash("a.ex:3");
        assert_missing_hash("a.ex:3   ");
        assert_missing_hash("a.ex:3\t");
        assert_missing_hash("  a.ex:3");
        assert_missing_hash(r#""a b.ex":3"#);
    }

    #[test]
    fn too_short() {
        assert_invalid_hash("a.ex:3 a1b2c3d4e5f r", "a1b2c3d4e5f");
        assert_invalid_hash("a.ex:3 a r", "a");
    }

    #[test]
    fn too_long() {
        assert_invalid_hash("a.ex:3 a1b2c3d4e5f6a r", "a1b2c3d4e5f6a");
        assert_invalid_hash("a.ex:3 a1b2c3d4e5f6a7b8c9d0 r", "a1b2c3d4e5f6a7b8c9d0");
    }

    #[test]
    fn uppercase() {
        assert_invalid_hash("a.ex:3 A1B2C3D4E5F6 r", "A1B2C3D4E5F6");
        assert_invalid_hash("a.ex:3 a1b2c3d4e5F6 r", "a1b2c3d4e5F6");
    }

    #[test]
    fn non_hex_characters() {
        assert_invalid_hash("a.ex:3 a1b2c3d4e5fg r", "a1b2c3d4e5fg");
        assert_invalid_hash("a.ex:3 a1b2c3d4e5f- r", "a1b2c3d4e5f-");
        assert_invalid_hash("a.ex:3 0xb2c3d4e5f6 r", "0xb2c3d4e5f6");
    }

    #[test]
    fn non_ascii_characters() {
        assert_invalid_hash("a.ex:3 a1b2c3d4e5é r", "a1b2c3d4e5é");
        assert_invalid_hash("a.ex:3 a1b2c3d4e5f٣ r", "a1b2c3d4e5f٣");
        assert_invalid_hash("a.ex:3 ａ1b2c3d4e5f6 r", "ａ1b2c3d4e5f6");
    }

    #[test]
    fn whole_file_marker_is_not_supported_yet() {
        assert_invalid_range("vendor/lib.js * Vendored code");
        assert_invalid_hash("vendor/lib.js:3 * Vendored code", "*");
    }

    #[test]
    fn hash_glued_to_reason() {
        assert_invalid_hash("a.ex:3 a1b2c3d4e5f6reason", "a1b2c3d4e5f6reason");
    }

    #[test]
    fn invalid_hash_is_reported_before_missing_reason() {
        assert_invalid_hash("a.ex:3 xyz", "xyz");
        assert_invalid_hash("a.ex:3 xyz  ", "xyz");
    }
}

mod reason_errors {
    use super::*;

    #[test]
    fn missing_reason() {
        assert_missing_reason("a.ex:3 a1b2c3d4e5f6");
    }

    #[test]
    fn whitespace_only_reason() {
        assert_missing_reason("a.ex:3 a1b2c3d4e5f6   ");
        assert_missing_reason("a.ex:3 a1b2c3d4e5f6\t");
        assert_missing_reason("a.ex:3 a1b2c3d4e5f6 \t ");
    }

    #[test]
    fn unicode_whitespace_only_reason() {
        assert_missing_reason("a.ex:3 a1b2c3d4e5f6 \u{a0}");
        assert_missing_reason("a.ex:3 a1b2c3d4e5f6 \u{3000} \u{a0}");
    }
}

mod construction {
    use super::*;

    #[test]
    fn valid_entry() {
        let entry = entry("lib/a.ex", (10, 14), H, "Some reason");
        assert_eq!(entry.path(), "lib/a.ex");
        assert_eq!(entry.range(), (10, 14));
        assert_eq!(entry.hash(), H);
        assert_eq!(entry.reason(), "Some reason");
    }

    #[test]
    fn any_non_empty_path_is_accepted() {
        for path in [
            "a",
            " ",
            ":",
            "#",
            "\"",
            "\\",
            "a b:c#d",
            "a\nb",
            "日本.ex",
            "/abs/a.ex",
            "../a.ex",
        ] {
            assert_eq!(entry(path, (1, 1), H, "r").path(), path);
        }
    }

    #[test]
    fn single_line_and_largest_ranges() {
        assert_eq!(entry("a.ex", (1, 1), H, "r").range(), (1, 1));
        assert_eq!(entry("a.ex", (7, 7), H, "r").range(), (7, 7));
        assert_eq!(entry("a.ex", (1, u32::MAX), H, "r").range(), (1, u32::MAX));
        assert_eq!(
            entry("a.ex", (u32::MAX, u32::MAX), H, "r").range(),
            (u32::MAX, u32::MAX)
        );
    }

    #[test]
    fn empty_path() {
        assert!(matches!(
            new_error("", (1, 1), H, "r"),
            EntryError::InvalidRange(_)
        ));
    }

    #[test]
    fn line_zero() {
        assert!(matches!(
            new_error("a.ex", (0, 0), H, "r"),
            EntryError::InvalidRange(_)
        ));
        assert!(matches!(
            new_error("a.ex", (0, 3), H, "r"),
            EntryError::InvalidRange(_)
        ));
    }

    #[test]
    fn end_before_start() {
        assert!(matches!(
            new_error("a.ex", (3, 2), H, "r"),
            EntryError::InvalidRange(_)
        ));
        assert!(matches!(
            new_error("a.ex", (u32::MAX, 1), H, "r"),
            EntryError::InvalidRange(_)
        ));
    }

    #[test]
    fn invalid_hash() {
        for hash in [
            "",
            "a1b2c3d4e5f",
            "a1b2c3d4e5f6a",
            "A1B2C3D4E5F6",
            "a1b2c3d4e5fg",
            "a1b2c3d4e5é",
            "*",
            " a1b2c3d4e5f6",
            "a1b2c3d4e5f6 ",
            "a1b2c3 4e5f6",
        ] {
            match new_error("a.ex", (1, 1), hash, "r") {
                EntryError::InvalidHash(reported) => assert_eq!(reported, hash),
                err => panic!("expected the hash {hash:?} to be invalid, got {err:?}"),
            }
        }
    }

    #[test]
    fn empty_reason() {
        for reason in [
            "",
            " ",
            "\t",
            " \t ",
            "\u{a0}",
            "\u{3000}",
            "\n",
            "\r\n",
            "\r",
            " \n \r\n ",
        ] {
            let err = new_error("a.ex", (1, 1), H, reason);
            assert!(
                matches!(err, EntryError::MissingReason),
                "{reason:?} gave {err:?}"
            );
        }
    }

    #[test]
    fn reason_is_trimmed() {
        assert_eq!(entry("a.ex", (1, 1), H, "  r  ").reason(), "r");
        assert_eq!(entry("a.ex", (1, 1), H, "\tr\t").reason(), "r");
        assert_eq!(entry("a.ex", (1, 1), H, "\u{a0}r\u{3000}").reason(), "r");
        assert_eq!(entry("a.ex", (1, 1), H, "\nr\r\n").reason(), "r");
    }

    #[test]
    fn line_breaks_in_the_reason_become_spaces() {
        assert_eq!(entry("a.ex", (1, 1), H, "a\nb").reason(), "a b");
        assert_eq!(entry("a.ex", (1, 1), H, "a\rb").reason(), "a b");
        assert_eq!(entry("a.ex", (1, 1), H, "a\r\nb").reason(), "a b");
        assert_eq!(entry("a.ex", (1, 1), H, "a\n\nb").reason(), "a  b");
        assert_eq!(entry("a.ex", (1, 1), H, "a\r\n\r\nb").reason(), "a  b");
        assert_eq!(entry("a.ex", (1, 1), H, "a\n\rb").reason(), "a  b");
        assert_eq!(
            entry("a.ex", (1, 1), H, "one\ntwo\nthree").reason(),
            "one two three"
        );
    }

    #[test]
    fn inner_whitespace_of_the_reason_is_kept() {
        assert_eq!(entry("a.ex", (1, 1), H, "a  b \t c").reason(), "a  b \t c");
    }

    #[test]
    fn errors_follow_field_order() {
        assert!(matches!(
            new_error("", (0, 0), "x", ""),
            EntryError::InvalidRange(_)
        ));
        assert!(matches!(
            new_error("a.ex", (1, 1), "x", ""),
            EntryError::InvalidHash(_)
        ));
    }

    #[test]
    fn entry_with_a_multi_line_reason_is_written_on_one_line() {
        let entry = entry("a.ex", (3, 3), H, "first\r\nsecond\n");
        assert_eq!(
            written(&entry),
            "\na.ex\n:3         a1b2c3d4e5f6 first second\n"
        );
    }

    #[test]
    fn parsed_reason_goes_through_the_same_rules() {
        assert_entry("a.ex:3 a1b2c3d4e5f6 a\rb", "a.ex", (3, 3), "a b");
        assert_entry("a.ex:3 a1b2c3d4e5f6 r\r", "a.ex", (3, 3), "r");
        assert_eq!(parse_entry("a.ex:3 a1b2c3d4e5f6 a\rb").reason(), "a b");
    }
}

mod formatting {
    use super::*;

    fn assert_written(range: (u32, u32), line: &str) {
        assert_eq!(
            written(&entry("lib/a.ex", range, H, "Some reason")),
            format!("\nlib/a.ex\n{line}\n"),
            "range {range:?}"
        );
    }

    #[test]
    fn lines_are_padded_to_ten_characters() {
        assert_written((3, 3), ":3         a1b2c3d4e5f6 Some reason");
        assert_written((42, 42), ":42        a1b2c3d4e5f6 Some reason");
        assert_written((10, 14), ":10-14     a1b2c3d4e5f6 Some reason");
        assert_written((998, 1002), ":998-1002  a1b2c3d4e5f6 Some reason");
    }

    #[test]
    fn lines_of_ten_characters() {
        assert_written((1234, 1234), ":1234      a1b2c3d4e5f6 Some reason");
        assert_written((1234, 5678), ":1234-5678 a1b2c3d4e5f6 Some reason");
        assert_written(
            (123456789, 123456789),
            ":123456789 a1b2c3d4e5f6 Some reason",
        );
    }

    #[test]
    fn longer_lines_are_followed_by_one_space() {
        assert_written((9999, 10000), ":9999-10000 a1b2c3d4e5f6 Some reason");
        assert_written((12345, 12399), ":12345-12399 a1b2c3d4e5f6 Some reason");
        assert_written((u32::MAX, u32::MAX), ":4294967295 a1b2c3d4e5f6 Some reason");
    }

    #[test]
    fn path_that_needs_quotes() {
        assert_eq!(
            written(&entry("docs/my file.ex", (42, 42), H, "r")),
            "\n\"docs/my file.ex\"\n:42        a1b2c3d4e5f6 r\n"
        );
        assert_eq!(
            written(&entry("a\tb", (1, 2), H, "r")),
            "\n\"a\\tb\"\n:1-2       a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn reason_inner_whitespace_is_kept() {
        assert_eq!(
            written(&entry("a.ex", (3, 3), H, "a  b \t c")),
            "\na.ex\n:3         a1b2c3d4e5f6 a  b \t c\n"
        );
    }

    #[test]
    fn parsed_entry_is_written_normalized() {
        let parsed = parse_entry(" \t\"a.ex\" \t:+03-0004 \t a1b2c3d4e5f6 \t some   reason \t ");
        assert_eq!(
            written(&parsed),
            "\na.ex\n:3-4       a1b2c3d4e5f6 some   reason\n"
        );
    }
}

mod round_trip {
    use super::*;

    const PATHS: &[&str] = &[
        "a.ex",
        "lib/a.ex",
        "./a.ex",
        "../a.ex",
        "/home/me/a.ex",
        "docs/my file.ex",
        " a.ex",
        "a.ex ",
        ":",
        "a:b.ex",
        "a.ex:3",
        "#a.ex",
        "lib/a#b.ex",
        "a\"b.ex",
        "\"a\":3",
        "a\\b",
        r"C:\lib\a.ex",
        "a\tb",
        "a\nb",
        "a\0b",
        "a\u{1}b",
        "a\u{b}b",
        "a\u{a0}b",
        "a\u{3000}b",
        "\u{feff}a.ex",
        "lib/café/日本.ex",
        "😀.ex",
        "*",
        "-",
        "+++",
        "=======",
        "a1b2c3d4e5f6",
    ];

    const REASONS: &[&str] = &[
        "r",
        "Some reason",
        "a  b",
        "a\tb",
        "See #12",
        "# not a comment",
        "\"quoted\"",
        "a:b \\ c",
        "a1b2c3d4e5f6",
        "b.ex:4 0123456789ab",
        "café 日本語 😀",
    ];

    const HASHES: &[&str] = &["a1b2c3d4e5f6", "000000000000", "ffffffffffff"];

    #[test]
    fn formatted_entries_parse_back() {
        for path in PATHS {
            for reason in REASONS {
                for hash in HASHES {
                    for range in [(1, 1), (10, 14), (1, u32::MAX)] {
                        let entry = entry(path, range, hash, reason);
                        let text = written(&entry);
                        assert_eq!(parse_entry(&text), entry, "written as {text:?}");
                    }
                }
            }
        }
    }
}
