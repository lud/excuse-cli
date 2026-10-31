use super::*;
use crate::excuse_parser::parse_raw_block_ref;

fn assert_round_trip(path: &str, range: (u32, u32)) {
    let formatted = format_path(path, range);
    match parse_raw_block_ref(&formatted) {
        Ok(parsed) => assert_eq!(
            parsed,
            (path.to_string(), range.0, range.1),
            "{path:?} {range:?} was formatted as {formatted:?}"
        ),
        Err(err) => panic!(
            "{path:?} {range:?} was formatted as {formatted:?}, which fails to parse: {err:?}"
        ),
    }
}

mod lines {
    use super::*;

    #[test]
    fn single_line() {
        assert_eq!(format_path("lib/a.ex", (12, 12)), "lib/a.ex:12");
    }

    #[test]
    fn line_range() {
        assert_eq!(format_path("lib/a.ex", (10, 14)), "lib/a.ex:10-14");
    }

    #[test]
    fn first_line() {
        assert_eq!(format_path("a.ex", (1, 1)), "a.ex:1");
    }

    #[test]
    fn largest_line_numbers() {
        assert_eq!(format_path("a.ex", (1, 4294967295)), "a.ex:1-4294967295");
        assert_eq!(
            format_path("a.ex", (4294967295, 4294967295)),
            "a.ex:4294967295"
        );
    }
}

mod unquoted_paths {
    use super::*;

    #[test]
    fn plain_paths() {
        assert_eq!(format_path("a.ex", (3, 3)), "a.ex:3");
        assert_eq!(format_path("lib/my-mod_1.ex", (3, 3)), "lib/my-mod_1.ex:3");
        assert_eq!(format_path("./a.ex", (3, 3)), "./a.ex:3");
        assert_eq!(format_path("../a.ex", (3, 3)), "../a.ex:3");
        assert_eq!(format_path("/home/me/a.ex", (3, 3)), "/home/me/a.ex:3");
        assert_eq!(format_path("lib/", (3, 3)), "lib/:3");
    }

    #[test]
    fn unicode_does_not_need_quotes() {
        assert_eq!(
            format_path("lib/café/日本.ex", (7, 7)),
            "lib/café/日本.ex:7"
        );
        assert_eq!(format_path("😀.ex", (7, 7)), "😀.ex:7");
    }

    #[test]
    fn other_punctuation_does_not_need_quotes() {
        assert_eq!(format_path("a'b.ex", (3, 3)), "a'b.ex:3");
        assert_eq!(format_path("a$b(c)[d]{e}.ex", (3, 3)), "a$b(c)[d]{e}.ex:3");
        assert_eq!(format_path("a,b;c=d+e@f.ex", (3, 3)), "a,b;c=d+e@f.ex:3");
    }
}

mod quoted_paths {
    use super::*;

    #[test]
    fn space_needs_quotes() {
        assert_eq!(
            format_path("docs/my file.ex", (42, 42)),
            r#""docs/my file.ex":42"#
        );
        assert_eq!(
            format_path("docs/my file.ex", (10, 14)),
            r#""docs/my file.ex":10-14"#
        );
    }

    #[test]
    fn leading_and_trailing_spaces_need_quotes() {
        assert_eq!(format_path(" a.ex", (3, 3)), r#"" a.ex":3"#);
        assert_eq!(format_path("a.ex ", (3, 3)), r#""a.ex ":3"#);
        assert_eq!(format_path(" ", (3, 3)), r#"" ":3"#);
    }

    #[test]
    fn unicode_whitespace_needs_quotes_and_stays_literal() {
        assert_eq!(format_path("a\u{a0}b.ex", (3, 3)), "\"a\u{a0}b.ex\":3");
        assert_eq!(format_path("a\u{3000}b.ex", (3, 3)), "\"a\u{3000}b.ex\":3");
        assert_eq!(format_path("a\u{2028}b.ex", (3, 3)), "\"a\u{2028}b.ex\":3");
    }

    #[test]
    fn hash_sign_needs_quotes() {
        assert_eq!(format_path("lib/a#b.ex", (3, 3)), r##""lib/a#b.ex":3"##);
        assert_eq!(format_path("#a.ex", (3, 3)), r##""#a.ex":3"##);
    }

    #[test]
    fn colon_needs_quotes() {
        assert_eq!(format_path("a:b.ex", (3, 3)), r#""a:b.ex":3"#);
        assert_eq!(format_path("a.ex:", (3, 3)), r#""a.ex:":3"#);
        assert_eq!(format_path(":a.ex", (3, 3)), r#"":a.ex":3"#);
        assert_eq!(format_path("a::b.ex", (3, 4)), r#""a::b.ex":3-4"#);
        assert_eq!(format_path(":", (3, 3)), r#"":":3"#);
    }

    #[test]
    fn double_quote_is_escaped() {
        assert_eq!(format_path(r#"a"b.ex"#, (3, 3)), r#""a\"b.ex":3"#);
        assert_eq!(format_path(r#""a.ex"#, (3, 3)), r#""\"a.ex":3"#);
        assert_eq!(format_path(r#"a:"b"#, (3, 3)), r#""a:\"b":3"#);
    }

    #[test]
    fn backslash_is_escaped() {
        assert_eq!(format_path(r"C:\lib\a.ex", (3, 3)), r#""C:\\lib\\a.ex":3"#);
        assert_eq!(format_path(r"a\", (3, 3)), r#""a\\":3"#);
    }

    #[test]
    fn colon_inside_a_quoted_path_stays_literal() {
        assert_eq!(format_path("my dir/a:b.ex", (3, 3)), r#""my dir/a:b.ex":3"#);
    }

    #[test]
    fn unicode_inside_a_quoted_path_stays_literal() {
        assert_eq!(
            format_path("lib/日本 語.ex", (3, 3)),
            r#""lib/日本 語.ex":3"#
        );
    }

    #[test]
    fn short_escapes() {
        assert_eq!(format_path("a\tb.ex", (3, 3)), r#""a\tb.ex":3"#);
        assert_eq!(format_path("a\nb.ex", (3, 3)), r#""a\nb.ex":3"#);
        assert_eq!(format_path("a\rb.ex", (3, 3)), r#""a\rb.ex":3"#);
        assert_eq!(format_path("a\u{8}b.ex", (3, 3)), r#""a\bb.ex":3"#);
        assert_eq!(format_path("a\u{c}b.ex", (3, 3)), r#""a\fb.ex":3"#);
        assert_eq!(format_path("a\r\nb.ex", (3, 3)), r#""a\r\nb.ex":3"#);
    }

    #[test]
    fn other_control_characters_use_uppercase_unicode_escapes() {
        assert_eq!(format_path("a\0b.ex", (3, 3)), r#""a\u0000b.ex":3"#);
        assert_eq!(format_path("a\u{1}b.ex", (3, 3)), r#""a\u0001b.ex":3"#);
        assert_eq!(format_path("a\u{b}b.ex", (3, 3)), r#""a\u000Bb.ex":3"#);
        assert_eq!(format_path("a\u{1b}b.ex", (3, 3)), r#""a\u001Bb.ex":3"#);
        assert_eq!(format_path("a\u{1f}b.ex", (3, 3)), r#""a\u001Fb.ex":3"#);
        assert_eq!(format_path("a\u{7f}b.ex", (3, 3)), r#""a\u007Fb.ex":3"#);
    }

    #[test]
    fn several_characters_to_escape_in_a_row() {
        assert_eq!(format_path("\\\"\\", (3, 3)), r#""\\\"\\":3"#);
        assert_eq!(format_path("\"\"", (3, 3)), r#""\"\"":3"#);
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
        "lib/",
        r"C:\lib\a.ex",
        "docs/my file.ex",
        " a.ex",
        "a.ex ",
        " ",
        ":",
        "::",
        "a:b.ex",
        "a.ex:",
        ":a.ex",
        "a.ex:3",
        "a.ex:3-4",
        "-",
        "a-3",
        "#",
        "#a.ex",
        "lib/a#b.ex",
        "\"",
        "\"a.ex",
        "a.ex\"",
        "a\"b.ex",
        "a:\"b",
        "\"a\":3",
        "\\",
        "a\\",
        "\\\"\\",
        "a\\nb",
        "a\\u0041",
        "a\tb",
        "a\nb",
        "a\r\nb",
        "a\0b",
        "a\u{80}b",
        "a\u{85}b",
        "a\u{9f}b",
        "a\u{a0}b",
        "a\u{2028}b",
        "a\u{3000}b",
        "\u{feff}a.ex",
        "lib/café/日本.ex",
        "lib/日本 語.ex",
        "😀.ex",
        "a'b.ex",
        "+",
        "0",
    ];

    const RANGES: &[(u32, u32)] = &[(1, 1), (3, 3), (10, 14), (1, 4294967295)];

    #[test]
    fn formatted_block_refs_parse_back() {
        for path in PATHS {
            for range in RANGES {
                assert_round_trip(path, *range);
            }
        }
    }

    #[test]
    fn every_ascii_character_parses_back() {
        for byte in 0u8..=127 {
            let c = byte as char;
            assert_round_trip(&format!("a{c}b"), (3, 3));
            assert_round_trip(&c.to_string(), (3, 3));
        }
    }
}
