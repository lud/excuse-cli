use super::*;

fn parse(raw: &str) -> (String, u32, u32) {
    match parse_raw_block_ref(raw) {
        Ok(parsed) => parsed,
        Err(err) => panic!("expected {raw:?} to parse, got {err:?}"),
    }
}

fn assert_invalid_block_ref(raw: &str) {
    let result = parse_raw_block_ref(raw);
    assert!(
        matches!(result, Err(ParseError::InvalidBlockRef(_))),
        "expected {raw:?} to be an invalid block ref, got {result:?}"
    );
}

fn assert_invalid_line_no(raw: &str) {
    let result = parse_raw_block_ref(raw);
    assert!(
        matches!(result, Err(ParseError::InvalidLineNo(_))),
        "expected {raw:?} to have an invalid line number, got {result:?}"
    );
}

fn assert_invalid_range(raw: &str) {
    let result = parse_raw_block_ref(raw);
    assert!(
        matches!(result, Err(ParseError::InvalidRange(_))),
        "expected {raw:?} to have an invalid range, got {result:?}"
    );
}

fn block(path: &str, start: u32, end: u32) -> (String, u32, u32) {
    (path.to_string(), start, end)
}

mod raw_block_ref_lines {
    use super::*;

    #[test]
    fn single_line_is_a_one_line_range() {
        assert_eq!(parse("lib/a.ex:12"), block("lib/a.ex", 12, 12));
    }

    #[test]
    fn line_range() {
        assert_eq!(parse("lib/a.ex:10-14"), block("lib/a.ex", 10, 14));
    }

    #[test]
    fn explicit_single_line_range() {
        assert_eq!(parse("lib/a.ex:10-10"), block("lib/a.ex", 10, 10));
    }

    #[test]
    fn first_line() {
        assert_eq!(parse("a.ex:1"), block("a.ex", 1, 1));
    }

    #[test]
    fn leading_zeros_are_accepted() {
        assert_eq!(parse("a.ex:012"), block("a.ex", 12, 12));
        assert_eq!(parse("a.ex:007-010"), block("a.ex", 7, 10));
    }

    #[test]
    fn plus_sign_is_accepted() {
        assert_eq!(parse("a.ex:+12"), block("a.ex", 12, 12));
        assert_eq!(parse("a.ex:+3-+5"), block("a.ex", 3, 5));
    }

    #[test]
    fn largest_line_number() {
        assert_eq!(parse("a.ex:1-4294967295"), block("a.ex", 1, 4294967295));
    }

    #[test]
    fn line_zero_is_invalid() {
        assert_invalid_line_no("a.ex:0");
        assert_invalid_line_no("a.ex:000");
        assert_invalid_line_no("a.ex:+0");
        assert_invalid_line_no("a.ex:0-3");
        assert_invalid_line_no("a.ex:0-0");
    }

    #[test]
    fn end_before_start_is_invalid() {
        assert_invalid_range("a.ex:14-10");
        assert_invalid_range("a.ex:2-1");
    }

    #[test]
    fn missing_numbers_are_invalid() {
        assert_invalid_line_no("a.ex:");
        assert_invalid_line_no("a.ex:-");
        assert_invalid_line_no("a.ex:10-");
        assert_invalid_line_no("a.ex:-14");
    }

    #[test]
    fn negative_numbers_are_invalid() {
        assert_invalid_line_no("a.ex:-3-5");
        assert_invalid_line_no("a.ex:3--5");
    }

    #[test]
    fn more_than_two_numbers_is_invalid() {
        assert_invalid_line_no("a.ex:3-4-5");
    }

    #[test]
    fn non_numeric_lines_are_invalid() {
        assert_invalid_line_no("a.ex:abc");
        assert_invalid_line_no("a.ex:12a");
        assert_invalid_line_no("a.ex:1.5");
        assert_invalid_line_no("a.ex:1,5");
        assert_invalid_line_no("a.ex:１２");
    }

    #[test]
    fn plus_sign_alone_is_invalid() {
        assert_invalid_line_no("a.ex:+");
        assert_invalid_line_no("a.ex:++3");
    }

    #[test]
    fn whitespace_in_lines_is_invalid() {
        assert_invalid_line_no("a.ex: 12");
        assert_invalid_line_no("a.ex:12 ");
        assert_invalid_line_no("a.ex:10 -14");
        assert_invalid_line_no("a.ex:10- 14");
        assert_invalid_line_no("a.ex:12\n");
        assert_invalid_line_no("a.ex:12\r\n");
        assert_invalid_line_no("a.ex:12\t");
    }

    #[test]
    fn trailing_text_after_lines_is_invalid() {
        assert_invalid_line_no("a.ex:12 some reason");
    }

    #[test]
    fn line_number_overflow_is_invalid() {
        assert_invalid_line_no("a.ex:4294967296");
        assert_invalid_line_no("a.ex:1-4294967296");
        assert_invalid_line_no("a.ex:99999999999999999999999");
    }
}

mod raw_block_ref_unquoted_path {
    use super::*;

    #[test]
    fn missing_colon_is_invalid() {
        assert_invalid_block_ref("lib/a.ex");
        assert_invalid_block_ref("lib/a.ex12");
    }

    #[test]
    fn empty_input_is_invalid() {
        assert_invalid_block_ref("");
    }

    #[test]
    fn empty_path_is_invalid() {
        assert_invalid_block_ref(":12");
        assert_invalid_block_ref(":1-3");
    }

    #[test]
    fn splits_on_the_last_colon() {
        assert_eq!(parse("a:b.ex:3"), block("a:b.ex", 3, 3));
        assert_eq!(parse("a::b.ex:3-4"), block("a::b.ex", 3, 4));
    }

    #[test]
    fn path_ending_with_a_colon() {
        assert_eq!(parse("a.ex::3"), block("a.ex:", 3, 3));
    }

    #[test]
    fn empty_segments_are_kept() {
        assert_eq!(parse("a::b.ex:3"), block("a::b.ex", 3, 3));
        assert_eq!(parse("a:::b.ex:3"), block("a:::b.ex", 3, 3));
        assert_eq!(parse("a.ex:::3"), block("a.ex::", 3, 3));
        assert_eq!(parse(":a.ex:3"), block(":a.ex", 3, 3));
        assert_eq!(parse("::a.ex:3-4"), block("::a.ex", 3, 4));
        assert_eq!(parse("::3"), block(":", 3, 3));
    }

    #[test]
    fn colon_after_the_lines_is_invalid() {
        assert_invalid_line_no("a.ex:3:");
    }

    #[test]
    fn path_kept_verbatim_without_normalization() {
        assert_eq!(parse("./a.ex:3"), block("./a.ex", 3, 3));
        assert_eq!(parse("lib/../a.ex:3"), block("lib/../a.ex", 3, 3));
        assert_eq!(parse("../a.ex:3"), block("../a.ex", 3, 3));
        assert_eq!(parse("lib//a.ex:3"), block("lib//a.ex", 3, 3));
        assert_eq!(parse("lib/:3"), block("lib/", 3, 3));
    }

    #[test]
    fn absolute_path() {
        assert_eq!(parse("/home/me/a.ex:3"), block("/home/me/a.ex", 3, 3));
    }

    #[test]
    fn windows_path() {
        assert_eq!(parse(r"C:\lib\a.ex:3"), block(r"C:\lib\a.ex", 3, 3));
    }

    #[test]
    fn spaces_are_part_of_the_path() {
        assert_eq!(
            parse("docs/my file.ex:42"),
            block("docs/my file.ex", 42, 42)
        );
        assert_eq!(parse(" a.ex:3"), block(" a.ex", 3, 3));
        assert_eq!(parse("a.ex :3"), block("a.ex ", 3, 3));
    }

    #[test]
    fn hash_sign_is_part_of_the_path() {
        assert_eq!(parse("lib/a#b.ex:3"), block("lib/a#b.ex", 3, 3));
        assert_eq!(parse("#a.ex:3"), block("#a.ex", 3, 3));
    }

    #[test]
    fn quote_after_the_first_character_is_part_of_the_path() {
        assert_eq!(parse(r#"a"b.ex:3"#), block(r#"a"b.ex"#, 3, 3));
        assert_eq!(parse(r#"a.ex":3"#), block(r#"a.ex""#, 3, 3));
    }

    #[test]
    fn backslash_is_not_an_escape_outside_quotes() {
        assert_eq!(parse(r"a\nb.ex:3"), block(r"a\nb.ex", 3, 3));
    }

    #[test]
    fn unicode_path() {
        assert_eq!(parse("lib/café/日本.ex:7"), block("lib/café/日本.ex", 7, 7));
    }

    #[test]
    fn dash_in_path() {
        assert_eq!(parse("lib/my-mod-1.ex:3-4"), block("lib/my-mod-1.ex", 3, 4));
    }
}

mod raw_block_ref_quoted_path {
    use super::*;

    #[test]
    fn quoted_path() {
        assert_eq!(
            parse(r#""docs/my file.ex":42"#),
            block("docs/my file.ex", 42, 42)
        );
    }

    #[test]
    fn quoted_path_with_line_range() {
        assert_eq!(
            parse(r#""docs/my file.ex":10-14"#),
            block("docs/my file.ex", 10, 14)
        );
    }

    #[test]
    fn quoted_path_without_special_characters() {
        assert_eq!(parse(r#""a.ex":3"#), block("a.ex", 3, 3));
    }

    #[test]
    fn quoted_path_containing_colons() {
        assert_eq!(parse(r#""a:b.ex":3"#), block("a:b.ex", 3, 3));
        assert_eq!(parse(r#""a.ex:12":3"#), block("a.ex:12", 3, 3));
    }

    #[test]
    fn quoted_path_containing_hash_sign() {
        assert_eq!(parse(r##""lib/a#b.ex":3"##), block("lib/a#b.ex", 3, 3));
    }

    #[test]
    fn escaped_quote() {
        assert_eq!(parse(r#""a\"b.ex":3"#), block(r#"a"b.ex"#, 3, 3));
    }

    #[test]
    fn quoted_windows_path() {
        assert_eq!(
            parse(r#""C:\\my dir\\a.ex":3-4"#),
            block(r"C:\my dir\a.ex", 3, 4)
        );
    }

    #[test]
    fn escaped_backslash() {
        assert_eq!(parse(r#""C:\\lib\\a.ex":3"#), block(r"C:\lib\a.ex", 3, 3));
    }

    #[test]
    fn escaped_backslash_before_closing_quote() {
        assert_eq!(parse(r#""a\\":3"#), block(r"a\", 3, 3));
    }

    #[test]
    fn whitespace_escapes() {
        assert_eq!(parse(r#""a\tb.ex":3"#), block("a\tb.ex", 3, 3));
        assert_eq!(parse(r#""a\nb.ex":3"#), block("a\nb.ex", 3, 3));
        assert_eq!(parse(r#""a\rb.ex":3"#), block("a\rb.ex", 3, 3));
    }

    #[test]
    fn control_character_escapes() {
        assert_eq!(parse(r#""a\bb.ex":3"#), block("a\u{8}b.ex", 3, 3));
        assert_eq!(parse(r#""a\fb.ex":3"#), block("a\u{c}b.ex", 3, 3));
    }

    #[test]
    fn short_unicode_escape() {
        assert_eq!(parse(r#""caf\u00e9.ex":3"#), block("café.ex", 3, 3));
        assert_eq!(parse(r#""caf\u00E9.ex":3"#), block("café.ex", 3, 3));
    }

    #[test]
    fn long_unicode_escape() {
        assert_eq!(parse(r#""\U0001F600.ex":3"#), block("😀.ex", 3, 3));
    }

    #[test]
    fn unescaped_unicode() {
        assert_eq!(
            parse(r#""lib/日本 語.ex":3"#),
            block("lib/日本 語.ex", 3, 3)
        );
    }

    #[test]
    fn several_escapes_in_a_row() {
        assert_eq!(parse(r#""\\\"\\":3"#), block(r#"\"\"#, 3, 3));
    }

    #[test]
    fn quoted_path_kept_verbatim_without_normalization() {
        assert_eq!(
            parse(r#""./my dir/../a.ex":3"#),
            block("./my dir/../a.ex", 3, 3)
        );
    }

    #[test]
    fn literal_tab_is_accepted() {
        assert_eq!(parse("\"a\tb.ex\":3"), block("a\tb.ex", 3, 3));
    }

    #[test]
    fn empty_quoted_path_is_invalid() {
        assert_invalid_block_ref(r#""":3"#);
    }

    #[test]
    fn unterminated_quote_is_invalid() {
        assert_invalid_block_ref(r#""a.ex:3"#);
        assert_invalid_block_ref(r#""a.ex\":3"#);
        assert_invalid_block_ref(r#"""#);
    }

    #[test]
    fn missing_colon_after_quoted_path_is_invalid() {
        assert_invalid_block_ref(r#""a.ex""#);
        assert_invalid_block_ref(r#""a.ex"3"#);
        assert_invalid_block_ref(r#""a:b""#);
    }

    #[test]
    fn whole_range_inside_the_quotes_is_invalid() {
        assert_invalid_block_ref(r#""a.ex:3""#);
        assert_invalid_block_ref(r#""a.ex:3-4""#);
        assert_invalid_block_ref(r#""C:\\lib\\a.ex:3""#);
    }

    #[test]
    fn text_between_closing_quote_and_colon_is_invalid() {
        assert_invalid_block_ref(r#""a.ex"b:3"#);
        assert_invalid_block_ref(r#""a.ex" :3"#);
        assert_invalid_block_ref(r#""a"":3"#);
        assert_invalid_block_ref(r#""a""b":3"#);
        assert_invalid_block_ref(r#""a:b"x:3"#);
        assert_invalid_block_ref(r#""a"b:c":3"#);
    }

    #[test]
    fn invalid_lines_after_quoted_path_are_invalid() {
        assert_invalid_line_no(r#""a.ex":"#);
        assert_invalid_line_no(r#""a.ex":0"#);
        assert_invalid_line_no(r#""a.ex": 3"#);
        assert_invalid_range(r#""a.ex":5-3"#);
    }

    #[test]
    fn quoted_path_must_be_the_only_segment() {
        assert_invalid_block_ref(r#""foo":"bar":123"#);
        assert_invalid_block_ref(r#""a.ex":3:4"#);
        assert_invalid_block_ref(r#""a:b.ex":3:4"#);
        assert_invalid_block_ref(r#""a":b:3"#);
        assert_invalid_block_ref(r#"a:"b":3"#);
        assert_invalid_block_ref(r#"a:"b.ex:3"#);
        assert_invalid_block_ref(r#""a"::3"#);
        assert_invalid_block_ref(r#"::"a":3"#);
    }

    #[test]
    fn unknown_escape_is_invalid() {
        assert_invalid_block_ref(r#""a\qb.ex":3"#);
        assert_invalid_block_ref(r#""a\ b.ex":3"#);
        assert_invalid_block_ref(r#""a\'b.ex":3"#);
    }

    #[test]
    fn escapes_from_json_and_toml_1_1_are_invalid() {
        assert_invalid_block_ref(r#""a\/b.ex":3"#);
        assert_invalid_block_ref(r#""a\x41.ex":3"#);
    }

    #[test]
    fn escaped_control_characters_are_accepted() {
        assert_eq!(parse(r#""a\u001fb.ex":3"#), block("a\u{1f}b.ex", 3, 3));
        assert_eq!(parse(r#""a\u007fb.ex":3"#), block("a\u{7f}b.ex", 3, 3));
    }

    #[test]
    fn escape_character_escape_is_invalid() {
        assert_invalid_block_ref(r#""a\eb.ex":3"#);
    }

    #[test]
    fn truncated_unicode_escape_is_invalid() {
        assert_invalid_block_ref(r#""a\u00e":3"#);
        assert_invalid_block_ref(r#""a\U0001F60":3"#);
        assert_invalid_block_ref(r#""a\u":3"#);
    }

    #[test]
    fn non_hex_unicode_escape_is_invalid() {
        assert_invalid_block_ref(r#""a\u00g9":3"#);
        assert_invalid_block_ref(r#""a\u+0e9":3"#);
    }

    #[test]
    fn unicode_escape_outside_scalar_values_is_invalid() {
        assert_invalid_block_ref(r#""a\uD800":3"#);
        assert_invalid_block_ref(r#""a\uDFFF":3"#);
        assert_invalid_block_ref(r#""a\U00110000":3"#);
        assert_invalid_block_ref(r#""a\UFFFFFFFF":3"#);
    }

    #[test]
    fn backslash_at_end_of_input_is_invalid() {
        assert_invalid_block_ref(r#""a\"#);
    }

    #[test]
    fn literal_control_characters_are_invalid() {
        assert_invalid_block_ref("\"a\nb.ex\":3");
        assert_invalid_block_ref("\"a\rb.ex\":3");
        assert_invalid_block_ref("\"a\r\nb.ex\":3");
        assert_invalid_block_ref("\"a\0b.ex\":3");
        assert_invalid_block_ref("\"a\u{8}b.ex\":3");
        assert_invalid_block_ref("\"a\u{1b}b.ex\":3");
        assert_invalid_block_ref("\"a\u{1f}b.ex\":3");
        assert_invalid_block_ref("\"a\u{7f}b.ex\":3");
    }
}
