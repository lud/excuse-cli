use super::*;

const BOM: &[u8] = b"\xEF\xBB\xBF";

fn escaped(line: &[u8]) -> String {
    line.escape_ascii().to_string()
}

fn assert_lines(bytes: &[u8], expected: &[&[u8]]) {
    let actual: Vec<String> = from_bytes(bytes).0.iter().map(|l| escaped(l)).collect();
    let expected: Vec<String> = expected.iter().map(|l| escaped(l)).collect();
    assert_eq!(actual, expected, "lines of b\"{}\"", escaped(bytes));
}

fn hash(bytes: &[u8], range: (u32, u32)) -> String {
    match from_bytes(bytes).hash_range(range) {
        Ok(hash) => hash,
        Err(err) => panic!(
            "hashing {range:?} of b\"{}\" failed: {err:?}",
            escaped(bytes)
        ),
    }
}

fn assert_out_of_bounds(bytes: &[u8], range: (u32, u32)) {
    match from_bytes(bytes).hash_range(range) {
        Err(RangeError::OutOfBoundsRange(reported)) => assert_eq!(reported, range),
        Ok(hash) => panic!(
            "expected {range:?} of b\"{}\" to be out of bounds, got hash {hash:?}",
            escaped(bytes)
        ),
    }
}

mod splitting {
    use super::*;

    #[test]
    fn empty_file_has_no_lines() {
        assert_lines(b"", &[]);
    }

    #[test]
    fn single_line_without_newline() {
        assert_lines(b"a", &[b"a"]);
    }

    #[test]
    fn newline_ends_the_line_it_follows() {
        assert_lines(b"a\n", &[b"a"]);
        assert_lines(b"a\nb\n", &[b"a", b"b"]);
    }

    #[test]
    fn last_line_without_newline() {
        assert_lines(b"a\nb", &[b"a", b"b"]);
    }

    #[test]
    fn lone_newline_is_one_empty_line() {
        assert_lines(b"\n", &[b""]);
        assert_lines(b"\n\n", &[b"", b""]);
    }

    #[test]
    fn empty_lines_are_kept() {
        assert_lines(b"a\n\n", &[b"a", b""]);
        assert_lines(b"\na", &[b"", b"a"]);
        assert_lines(b"a\n\n\nb\n", &[b"a", b"", b"", b"b"]);
    }

    #[test]
    fn crlf_line_endings() {
        assert_lines(b"a\r\nb\r\n", &[b"a", b"b"]);
        assert_lines(b"a\r\nb", &[b"a", b"b"]);
        assert_lines(b"\r\n", &[b""]);
    }

    #[test]
    fn mixed_line_endings() {
        assert_lines(b"a\r\nb\nc\r\nd", &[b"a", b"b", b"c", b"d"]);
    }

    #[test]
    fn lone_carriage_return_does_not_end_a_line() {
        assert_lines(b"a\rb\n", &[b"a\rb"]);
        assert_lines(b"a\rb\rc", &[b"a\rb\rc"]);
    }

    #[test]
    fn trailing_carriage_return_is_trimmed() {
        assert_lines(b"a\r", &[b"a"]);
        assert_lines(b"a\r\r\n", &[b"a"]);
    }

    #[test]
    fn many_lines() {
        let content: String = (1..=10_000).map(|i| format!("line {i}\n")).collect();
        let lines = from_bytes(content.as_bytes()).0;
        assert_eq!(lines.len(), 10_000);
        assert_eq!(escaped(&lines[0]), "line 1");
        assert_eq!(escaped(&lines[9_999]), "line 10000");
    }
}

mod trimming {
    use super::*;

    #[test]
    fn trailing_spaces_and_tabs_are_trimmed() {
        assert_lines(b"a  \n", &[b"a"]);
        assert_lines(b"a\t\t\n", &[b"a"]);
        assert_lines(b"a \t \r\n", &[b"a"]);
    }

    #[test]
    fn trailing_form_feed_is_trimmed() {
        assert_lines(b"a\x0C\n", &[b"a"]);
    }

    #[test]
    fn trailing_vertical_tab_is_kept() {
        assert_lines(b"a\x0B\n", &[b"a\x0B"]);
        assert_lines(b"a\x0B \n", &[b"a\x0B"]);
    }

    #[test]
    fn whitespace_only_lines_become_empty() {
        assert_lines(b"   \n\t\n \t\r\n", &[b"", b"", b""]);
    }

    #[test]
    fn indentation_is_kept() {
        assert_lines(b"  a\n\tb\n \t c  \n", &[b"  a", b"\tb", b" \t c"]);
    }

    #[test]
    fn inner_whitespace_is_kept() {
        assert_lines(b"a  b \t c  \n", &[b"a  b \t c"]);
    }

    #[test]
    fn non_ascii_whitespace_is_kept() {
        assert_lines("a\u{a0}\n".as_bytes(), &["a\u{a0}".as_bytes()]);
        assert_lines("a\u{3000}\n".as_bytes(), &["a\u{3000}".as_bytes()]);
        assert_lines(b"a\xA0\n", &[b"a\xA0"]);
        assert_lines(b"a\x85\n", &[b"a\x85"]);
    }

    #[test]
    fn trailing_nul_is_kept() {
        assert_lines(b"a\0\n", &[b"a\0"]);
    }
}

mod bom {
    use super::*;

    #[test]
    fn leading_bom_is_dropped() {
        assert_lines(&[BOM, b"a\nb\n"].concat(), &[b"a", b"b"]);
    }

    #[test]
    fn bom_alone_is_an_empty_file() {
        assert_lines(BOM, &[]);
    }

    #[test]
    fn bom_followed_by_newline() {
        assert_lines(&[BOM, b"\n"].concat(), &[b""]);
    }

    #[test]
    fn bom_followed_by_whitespace() {
        assert_lines(&[BOM, b"  a\n"].concat(), &[b"  a"]);
    }

    #[test]
    fn only_the_first_bom_is_dropped() {
        assert_lines(&[BOM, BOM, b"a\n"].concat(), &[&[BOM, b"a"].concat()]);
    }

    #[test]
    fn bom_on_a_later_line_is_kept() {
        assert_lines(
            &[b"a\n", BOM, b"b\n"].concat(),
            &[b"a", &[BOM, b"b"].concat()],
        );
    }

    #[test]
    fn bom_after_leading_whitespace_is_kept() {
        assert_lines(&[b" ", BOM, b"a"].concat(), &[&[b" ", BOM, b"a"].concat()]);
    }

    #[test]
    fn partial_bom_is_kept() {
        assert_lines(b"\xEF\xBBa\n", &[b"\xEF\xBBa"]);
        assert_lines(b"\xEF\n", &[b"\xEF"]);
    }

    #[test]
    fn utf16_bom_is_kept() {
        assert_lines(b"\xFF\xFEa\n", &[b"\xFF\xFEa"]);
    }
}

mod non_utf8 {
    use super::*;

    #[test]
    fn invalid_utf8_bytes_are_kept() {
        assert_lines(b"caf\xE9\n\xFF\xFE\xFD\n", &[b"caf\xE9", b"\xFF\xFE\xFD"]);
    }

    #[test]
    fn truncated_utf8_sequence_is_kept() {
        assert_lines(b"a\xE6\x97\n", &[b"a\xE6\x97"]);
    }

    #[test]
    fn utf8_content_is_kept() {
        assert_lines(
            "café\n日本語\n".as_bytes(),
            &["café".as_bytes(), "日本語".as_bytes()],
        );
    }
}

mod hash_values {
    use super::*;

    #[test]
    fn single_line() {
        assert_eq!(hash(b"a\n", (1, 1)), "e6c632b61e96");
        assert_eq!(hash(b"a", (1, 1)), "e6c632b61e96");
    }

    #[test]
    fn lines_are_joined_with_newlines_without_a_trailing_one() {
        assert_eq!(hash(b"a\nb\n", (1, 2)), "c60f8ba575c1");
    }

    #[test]
    fn empty_line() {
        assert_eq!(hash(b"\n", (1, 1)), "2d06800538d3");
        assert_eq!(hash(b"a\n\nb\n", (2, 2)), "2d06800538d3");
    }

    #[test]
    fn whitespace_only_line_hashes_like_an_empty_line() {
        assert_eq!(hash(b" \t \r\n", (1, 1)), "2d06800538d3");
    }

    #[test]
    fn indented_lines() {
        assert_eq!(hash(b"  a\n\tb\n", (1, 2)), "4dc1c286ea52");
    }

    #[test]
    fn invalid_utf8_line() {
        assert_eq!(hash(b"\xFF\xFE\n", (1, 1)), "56e8c7c3d388");
    }

    #[test]
    fn leading_zeros_are_kept() {
        assert_eq!(hash(b"line 4527", (1, 1)), "00019c61941b");
        assert_eq!(hash(b"line 5565", (1, 1)), "000e59e589b0");
        assert_eq!(hash(b"line 7189", (1, 1)), "0006bc9135ae");
    }

    #[test]
    fn hash_is_twelve_lowercase_hex_characters() {
        for content in [&b"a"[..], b"B", b"line 4527", b"\xFF", b"  x = 1;"] {
            let hash = hash(content, (1, 1));
            assert_eq!(hash.len(), 12, "{hash:?}");
            assert!(
                hash.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
                "{hash:?}"
            );
        }
    }
}

mod hash_ranges {
    use super::*;

    const FILE: &[u8] = b"x\na\nb\ny\n";

    #[test]
    fn line_in_the_middle() {
        assert_eq!(hash(FILE, (2, 2)), "e6c632b61e96");
    }

    #[test]
    fn block_in_the_middle() {
        assert_eq!(hash(FILE, (2, 3)), "c60f8ba575c1");
    }

    #[test]
    fn first_line() {
        assert_eq!(hash(FILE, (1, 1)), hash(b"x", (1, 1)));
    }

    #[test]
    fn last_line() {
        assert_eq!(hash(FILE, (4, 4)), hash(b"y", (1, 1)));
    }

    #[test]
    fn last_line_without_trailing_newline() {
        assert_eq!(hash(b"x\na", (2, 2)), "e6c632b61e96");
    }

    #[test]
    fn whole_file() {
        assert_eq!(hash(FILE, (1, 4)), hash(b"x\na\nb\ny", (1, 4)));
        assert_eq!(hash(b"a\nb", (1, 2)), "c60f8ba575c1");
    }

    #[test]
    fn last_line_of_a_long_file() {
        let content: String = (1..=10_000).map(|i| format!("line {i}\n")).collect();
        assert_eq!(
            hash(content.as_bytes(), (10_000, 10_000)),
            hash(b"line 10000", (1, 1))
        );
    }

    #[test]
    fn same_block_at_different_positions_has_the_same_hash() {
        let content = b"a\nb\nc\nd\na\nb\n";
        assert_eq!(hash(content, (1, 2)), hash(content, (5, 6)));
    }
}

mod hash_equivalences {
    use super::*;

    #[test]
    fn crlf_and_lf_hash_the_same() {
        assert_eq!(hash(b"a\r\nb\r\n", (1, 2)), hash(b"a\nb\n", (1, 2)));
        assert_eq!(hash(b"a\r\nb\n", (1, 2)), hash(b"a\nb\n", (1, 2)));
    }

    #[test]
    fn trailing_whitespace_does_not_change_the_hash() {
        assert_eq!(hash(b"a  \nb\t\n", (1, 2)), hash(b"a\nb\n", (1, 2)));
    }

    #[test]
    fn bom_does_not_change_the_hash() {
        assert_eq!(
            hash(&[BOM, b"a\nb\n"].concat(), (1, 2)),
            hash(b"a\nb\n", (1, 2))
        );
    }

    #[test]
    fn lines_outside_the_range_do_not_change_the_hash() {
        assert_eq!(hash(b"a\nb\nc\n", (1, 2)), hash(b"a\nb\nz\n", (1, 2)));
        assert_eq!(hash(b"z\na\nb\n", (2, 3)), hash(b"q\na\nb\n", (2, 3)));
    }
}

mod hash_differences {
    use super::*;

    #[test]
    fn indentation_changes_the_hash() {
        assert_ne!(hash(b"  a\n", (1, 1)), hash(b"a\n", (1, 1)));
        assert_ne!(hash(b"  a\n", (1, 1)), hash(b"    a\n", (1, 1)));
    }

    #[test]
    fn tabs_and_spaces_hash_differently() {
        assert_ne!(hash(b"\ta\n", (1, 1)), hash(b"  a\n", (1, 1)));
        assert_ne!(hash(b"\ta\n", (1, 1)), hash(b" a\n", (1, 1)));
    }

    #[test]
    fn inner_whitespace_changes_the_hash() {
        assert_ne!(hash(b"a b\n", (1, 1)), hash(b"a  b\n", (1, 1)));
    }

    #[test]
    fn trailing_vertical_tab_changes_the_hash() {
        assert_ne!(hash(b"a\x0B\n", (1, 1)), hash(b"a\n", (1, 1)));
    }

    #[test]
    fn lone_carriage_return_changes_the_hash() {
        assert_ne!(hash(b"a\rb\n", (1, 1)), hash(b"a\nb\n", (1, 2)));
    }

    #[test]
    fn line_boundaries_change_the_hash() {
        assert_ne!(hash(b"ab\n", (1, 1)), hash(b"a\nb\n", (1, 2)));
    }

    #[test]
    fn empty_line_inside_the_block_changes_the_hash() {
        assert_ne!(hash(b"a\n\nb\n", (1, 3)), hash(b"a\nb\n", (1, 2)));
    }

    #[test]
    fn empty_line_at_the_block_edges_changes_the_hash() {
        assert_ne!(hash(b"a\n\n", (1, 2)), hash(b"a\n", (1, 1)));
        assert_ne!(hash(b"\na\n", (1, 2)), hash(b"a\n", (1, 1)));
    }

    #[test]
    fn range_size_changes_the_hash() {
        assert_ne!(hash(b"a\nb\nc\n", (1, 2)), hash(b"a\nb\nc\n", (1, 3)));
    }
}

mod out_of_bounds {
    use super::*;

    #[test]
    fn empty_file() {
        assert_out_of_bounds(b"", (1, 1));
    }

    #[test]
    fn bom_only_file() {
        assert_out_of_bounds(BOM, (1, 1));
    }

    #[test]
    fn end_past_the_last_line() {
        assert_out_of_bounds(b"a\nb\n", (1, 3));
        assert_out_of_bounds(b"a\nb\n", (2, 3));
    }

    #[test]
    fn trailing_newline_does_not_add_a_line() {
        assert_out_of_bounds(b"a\n", (2, 2));
        assert_out_of_bounds(b"a\nb\n", (3, 3));
    }

    #[test]
    fn start_past_the_last_line() {
        assert_out_of_bounds(b"a\nb\n", (3, 5));
        assert_out_of_bounds(b"a\nb\n", (100, 100));
    }

    #[test]
    fn largest_line_numbers() {
        assert_out_of_bounds(b"a\n", (1, u32::MAX));
        assert_out_of_bounds(b"a\n", (u32::MAX, u32::MAX));
    }

    #[test]
    fn line_zero() {
        assert_out_of_bounds(b"a\nb\n", (0, 0));
        assert_out_of_bounds(b"a\nb\n", (0, 1));
    }

    #[test]
    fn end_before_start() {
        assert_out_of_bounds(b"a\nb\nc\n", (3, 2));
        assert_out_of_bounds(b"a\nb\nc\n", (2, 1));
    }
}

mod line_count {
    use super::*;

    fn assert_line_count(bytes: &[u8], expected: u32) {
        assert_eq!(
            from_bytes(bytes).line_count(),
            expected,
            "line count of b\"{}\"",
            escaped(bytes)
        );
    }

    #[test]
    fn empty_file_has_no_lines() {
        assert_line_count(b"", 0);
    }

    #[test]
    fn bom_alone_has_no_lines() {
        assert_line_count(BOM, 0);
    }

    #[test]
    fn last_line_with_or_without_newline() {
        assert_line_count(b"a", 1);
        assert_line_count(b"a\n", 1);
        assert_line_count(b"a\nb", 2);
        assert_line_count(b"a\nb\n", 2);
    }

    #[test]
    fn blank_lines_are_counted() {
        assert_line_count(b"\n", 1);
        assert_line_count(b"\n\n\n", 3);
        assert_line_count(b"a\n\n\nb\n", 4);
        assert_line_count(b"a\n\n", 2);
        assert_line_count(b"  \n\t\n", 2);
    }

    #[test]
    fn crlf_lines_are_counted_once() {
        assert_line_count(b"a\r\nb\r\n", 2);
        assert_line_count(b"a\r\nb", 2);
    }

    #[test]
    fn lone_carriage_return_does_not_add_a_line() {
        assert_line_count(b"a\rb\n", 1);
    }

    #[test]
    fn very_long_file() {
        assert_line_count("line\n".repeat(200_000).as_bytes(), 200_000);
    }
}

mod window_hashes {
    use super::*;

    fn windows(bytes: &[u8], len: u32) -> Vec<String> {
        from_bytes(bytes).window_hashes(len).collect()
    }

    fn ranges(bytes: &[u8], len: u32) -> Vec<String> {
        let count = from_bytes(bytes).line_count();
        if len > count {
            return Vec::new();
        }
        (1..=count - len + 1)
            .map(|start| hash(bytes, (start, start + len - 1)))
            .collect()
    }

    const FILES: &[&[u8]] = &[
        b"a\nb\nc\nd\n",
        b"a\nb\nc\nd",
        b"\xEF\xBB\xBFa\r\nb  \r\n\tc\t\r\n",
        b"\n\n  \n\nx\n\n",
        b"a\n\nb\n\n\nc",
        b"\xFF\xFE\nlast line without a newline",
        b"\x0Bvertical tab\n \x0B\n",
        b"only one line",
        b"\n",
    ];

    #[test]
    fn every_window_hashes_like_the_same_range() {
        for bytes in FILES {
            let count = from_bytes(bytes).line_count();
            for len in 1..=count {
                assert_eq!(
                    windows(bytes, len),
                    ranges(bytes, len),
                    "{bytes:?}, {len} lines"
                );
            }
        }
    }

    #[test]
    fn known_hashes() {
        assert_eq!(
            windows(b"a\nb\na\nb\n", 2),
            vec![
                "c60f8ba575c1",
                hash(b"b\na", (1, 2)).as_str(),
                "c60f8ba575c1"
            ]
        );
        assert_eq!(windows(b"x\na", 1)[1], "e6c632b61e96");
    }

    #[test]
    fn no_window_longer_than_the_file() {
        assert_eq!(windows(b"a\nb\n", 3), Vec::<String>::new());
        assert_eq!(windows(b"", 1), Vec::<String>::new());
        assert_eq!(windows(b"a\nb\n", u32::MAX), Vec::<String>::new());
    }

    #[test]
    fn the_whole_file_is_one_window() {
        assert_eq!(windows(b"a\nb\n", 2), vec!["c60f8ba575c1"]);
    }
}
