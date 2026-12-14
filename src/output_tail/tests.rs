use super::*;

const MARKER: &str = "\u{2026}";

fn whole(bytes: &[u8]) -> Option<String> {
    let mut tail = OutputTail::new();
    tail.push(bytes);
    tail.finish()
}

fn in_chunks(bytes: &[u8], size: usize) -> Option<String> {
    let mut tail = OutputTail::new();
    for chunk in bytes.chunks(size) {
        tail.push(chunk);
    }
    tail.finish()
}

// The tail of the output, the same however the output was split when read.
fn tail(bytes: &[u8]) -> Option<String> {
    let expected = whole(bytes);
    for size in [1, 2, 3, 7, 4096, 8192] {
        assert_eq!(
            in_chunks(bytes, size),
            expected,
            "pushed in chunks of {size}"
        );
    }
    let mut tail = OutputTail::new();
    tail.push(b"");
    tail.push(bytes);
    tail.push(b"");
    assert_eq!(tail.finish(), expected, "with empty pushes around");
    expected
}

fn numbered(range: std::ops::RangeInclusive<usize>) -> String {
    range.map(|n| format!("line {n}\n")).collect()
}

fn left_out(count: usize, kept: &str) -> Option<String> {
    Some(format!("{MARKER} {count} earlier lines left out\n{kept}"))
}

mod no_output {
    use super::*;

    #[test]
    fn nothing_written() {
        assert_eq!(tail(b""), None);
        assert_eq!(OutputTail::new().finish(), None);
    }

    #[test]
    fn empty_lines_only() {
        for output in [&b"\n"[..], b"\n\n\n", b"\r\n", b"\n\r\n\n"] {
            assert_eq!(tail(output), None, "{output:?}");
        }
    }
}

mod lines {
    use super::*;

    #[test]
    fn one_line() {
        assert_eq!(tail(b"done\n"), Some("done".to_string()));
    }

    #[test]
    fn a_last_line_without_a_newline_counts() {
        assert_eq!(tail(b"done"), Some("done".to_string()));
        assert_eq!(tail(b"a\nb"), Some("a\nb".to_string()));
    }

    #[test]
    fn a_final_newline_adds_no_line() {
        assert_eq!(tail(b"a\nb\n"), Some("a\nb".to_string()));
    }

    #[test]
    fn crlf_line_ends_lose_their_carriage_return() {
        assert_eq!(tail(b"a\r\nb\r\n"), Some("a\nb".to_string()));
    }

    #[test]
    fn mixed_line_ends() {
        assert_eq!(tail(b"a\r\nb\nc\r\nd"), Some("a\nb\nc\nd".to_string()));
    }

    #[test]
    fn a_crlf_split_between_two_reads() {
        let mut tail = OutputTail::new();
        tail.push(b"a\r");
        tail.push(b"\nb");
        assert_eq!(tail.finish(), Some("a\nb".to_string()));
    }

    #[test]
    fn a_lone_carriage_return_stays_inside_its_line() {
        assert_eq!(
            tail(b"10%\r50%\r100%\ndone\n"),
            Some("10%\r50%\r100%\ndone".to_string())
        );
    }

    #[test]
    fn a_carriage_return_ending_the_output_stays() {
        assert_eq!(tail(b"a\r"), Some("a\r".to_string()));
    }

    #[test]
    fn only_the_carriage_return_just_before_the_newline_is_dropped() {
        assert_eq!(tail(b"a\r\r\nb"), Some("a\r\nb".to_string()));
    }

    #[test]
    fn empty_lines_at_the_end_are_removed() {
        assert_eq!(tail(b"a\n\n\n"), Some("a".to_string()));
        assert_eq!(tail(b"a\r\n\r\n"), Some("a".to_string()));
        assert_eq!(tail(b"a\n\r\n\n"), Some("a".to_string()));
    }

    #[test]
    fn empty_lines_inside_and_at_the_start_are_kept() {
        assert_eq!(
            tail(b"\n\nfirst\n\n\nlast\n\n"),
            Some("\n\nfirst\n\n\nlast".to_string())
        );
    }

    #[test]
    fn whitespace_lines_are_not_empty() {
        assert_eq!(tail(b"a\n  \n\t\n"), Some("a\n  \n\t".to_string()));
    }

    #[test]
    fn bytes_that_are_not_utf8_are_replaced() {
        assert_eq!(
            tail(b"caf\xe9 failed\n"),
            Some("caf\u{fffd} failed".to_string())
        );
        assert_eq!(tail(b"\xff\xfe\n"), Some("\u{fffd}\u{fffd}".to_string()));
    }

    #[test]
    fn a_character_split_between_two_reads_is_kept() {
        let mut tail = OutputTail::new();
        tail.push(b"caf\xc3");
        tail.push(b"\xa9\n");
        assert_eq!(tail.finish(), Some("caf\u{e9}".to_string()));
    }

    #[test]
    fn an_incomplete_character_at_the_end_is_replaced() {
        assert_eq!(tail(b"caf\xc3"), Some("caf\u{fffd}".to_string()));
    }

    #[test]
    fn a_nul_byte_is_kept() {
        assert_eq!(tail(b"a\0b\n"), Some("a\0b".to_string()));
    }
}

mod twenty_lines {
    use super::*;

    #[test]
    fn twenty_lines_are_kept_whole() {
        let output = numbered(1..=20);
        assert_eq!(tail(output.as_bytes()), Some(output.trim_end().to_string()));
    }

    #[test]
    fn one_line_more_is_counted_in_the_plural() {
        assert_eq!(
            tail(numbered(1..=21).as_bytes()),
            left_out(1, numbered(2..=21).trim_end())
        );
    }

    #[test]
    fn only_the_last_twenty_lines_are_kept() {
        assert_eq!(
            tail(numbered(1..=120).as_bytes()),
            left_out(100, numbered(101..=120).trim_end())
        );
    }

    #[test]
    fn a_last_line_without_a_newline_counts() {
        let output = format!("{}unterminated", numbered(1..=20));
        assert_eq!(
            tail(output.as_bytes()),
            left_out(1, &format!("{}unterminated", numbered(2..=20)))
        );
    }

    #[test]
    fn crlf_lines_are_counted_once() {
        let output: String = (1..=21).map(|n| format!("line {n}\r\n")).collect();
        assert_eq!(
            tail(output.as_bytes()),
            left_out(1, numbered(2..=21).trim_end())
        );
    }

    #[test]
    fn empty_lines_at_the_end_are_removed_before_counting() {
        let output = format!("{}\n\r\n\n", numbered(1..=20));
        assert_eq!(
            tail(output.as_bytes()),
            Some(numbered(1..=20).trim_end().to_string())
        );

        let output = format!("{}\n\n", numbered(1..=21));
        assert_eq!(
            tail(output.as_bytes()),
            left_out(1, numbered(2..=21).trim_end())
        );
    }

    #[test]
    fn empty_lines_inside_the_output_are_counted() {
        let output = format!("a\n{}z\n", "\n".repeat(23));
        assert_eq!(
            tail(output.as_bytes()),
            left_out(5, &format!("{}z", "\n".repeat(19)))
        );
    }

    #[test]
    fn a_million_lines() {
        let output = numbered(1..=1_000_000);
        let expected = left_out(999_980, numbered(999_981..=1_000_000).trim_end());
        assert_eq!(whole(output.as_bytes()), expected);
        assert_eq!(in_chunks(output.as_bytes(), 8192), expected);
    }

    #[test]
    fn a_million_empty_lines_at_the_end() {
        let output = format!("a\n{}", "\n".repeat(1_000_000));
        assert_eq!(whole(output.as_bytes()), Some("a".to_string()));
        assert_eq!(in_chunks(output.as_bytes(), 8192), Some("a".to_string()));
    }

    #[test]
    fn a_million_empty_lines_inside_the_output() {
        let output = format!("a\n{}z\n", "\n".repeat(1_000_000));
        let expected = left_out(999_982, &format!("{}z", "\n".repeat(19)));
        assert_eq!(whole(output.as_bytes()), expected);
        assert_eq!(in_chunks(output.as_bytes(), 8192), expected);
    }
}

mod bytes {
    use super::*;

    fn letters(letter: u8, count: usize) -> String {
        String::from(letter as char).repeat(count)
    }

    #[test]
    fn a_line_of_4096_bytes_is_kept_whole() {
        let line = letters(b'x', 4096);
        assert_eq!(tail(line.as_bytes()), Some(line.clone()));
    }

    #[test]
    fn a_line_of_4097_bytes_is_cut_to_its_end() {
        let line = format!("y{}", letters(b'x', 4096));
        assert_eq!(tail(line.as_bytes()), left_out(1, &letters(b'x', 4096)));
    }

    #[test]
    fn a_long_line_keeps_its_last_4096_bytes() {
        let line = format!("{}{}\n", letters(b'y', 5000), letters(b'x', 4096));
        assert_eq!(tail(line.as_bytes()), left_out(1, &letters(b'x', 4096)));
    }

    #[test]
    fn a_huge_line() {
        let line = format!("{}{}", letters(b'y', 10_000_000), letters(b'x', 4096));
        let expected = left_out(1, &letters(b'x', 4096));
        assert_eq!(whole(line.as_bytes()), expected);
        assert_eq!(in_chunks(line.as_bytes(), 8192), expected);
    }

    #[test]
    fn the_newlines_between_lines_count() {
        let output = format!("{}\n{}\n", letters(b'a', 2047), letters(b'b', 2048));
        assert_eq!(
            tail(output.as_bytes()),
            Some(format!("{}\n{}", letters(b'a', 2047), letters(b'b', 2048)))
        );

        let output = format!("{}\n{}\n", letters(b'a', 2048), letters(b'b', 2048));
        assert_eq!(
            tail(output.as_bytes()),
            left_out(
                1,
                &format!("{}\n{}", letters(b'a', 2047), letters(b'b', 2048))
            )
        );
    }

    #[test]
    fn the_cut_falls_inside_a_line_of_the_last_twenty() {
        // 25 lines of 300 bytes: the last 20 hold 6019 bytes. Their last 4096 bytes are the
        // last 183 bytes of the 12th line, then the 13 lines after it.
        let lines: Vec<String> = (0..25).map(|n| letters(b'a' + n, 300)).collect();
        let output = format!("{}\n", lines.join("\n"));
        assert_eq!(
            tail(output.as_bytes()),
            left_out(
                12,
                &format!("{}\n{}", letters(b'l', 183), lines[12..].join("\n"))
            )
        );
    }

    #[test]
    fn a_cut_right_after_a_newline_cuts_no_line() {
        let output = format!("{}\n{}\n", letters(b'a', 100), letters(b'b', 4096));
        assert_eq!(tail(output.as_bytes()), left_out(1, &letters(b'b', 4096)));
    }

    #[test]
    fn a_newline_starting_the_kept_text_is_dropped() {
        let output = format!("{}\n{}\n", letters(b'a', 100), letters(b'b', 4095));
        assert_eq!(tail(output.as_bytes()), left_out(1, &letters(b'b', 4095)));
    }

    #[test]
    fn an_empty_line_at_the_cut_is_left_out() {
        let output = format!("{}\n\n{}\n", letters(b'a', 100), letters(b'b', 4095));
        assert_eq!(tail(output.as_bytes()), left_out(2, &letters(b'b', 4095)));
    }

    #[test]
    fn a_cut_inside_a_character_moves_to_the_next_one() {
        let line = format!("{}x", "\u{e9}".repeat(2048));
        assert_eq!(
            tail(line.as_bytes()),
            left_out(1, &format!("{}x", "\u{e9}".repeat(2047)))
        );
    }

    #[test]
    fn a_cut_inside_a_character_of_an_earlier_line_moves_to_the_next_one() {
        let output = format!("{}\n{}\n", "\u{e9}".repeat(100), letters(b'x', 3996));
        assert_eq!(
            tail(output.as_bytes()),
            left_out(
                1,
                &format!("{}\n{}", "\u{e9}".repeat(49), letters(b'x', 3996))
            )
        );
    }

    #[test]
    fn a_huge_line_of_two_byte_characters() {
        let line = format!("{}x", "\u{e9}".repeat(10_000));
        assert_eq!(
            tail(line.as_bytes()),
            left_out(1, &format!("{}x", "\u{e9}".repeat(2047)))
        );
    }

    #[test]
    fn a_huge_line_of_bytes_that_are_not_utf8() {
        assert_eq!(tail(&[0xff; 20_000]), left_out(1, &"\u{fffd}".repeat(1365)));
    }

    #[test]
    fn a_huge_line_ending_with_crlf() {
        let output = format!("{}\r\nz\n", letters(b'y', 20_000));
        assert_eq!(
            tail(output.as_bytes()),
            left_out(1, &format!("{}\nz", letters(b'y', 4094)))
        );
    }

    #[test]
    fn replacement_characters_count_as_three_bytes() {
        assert_eq!(tail(&[0xff; 1365]), Some("\u{fffd}".repeat(1365)));
        assert_eq!(tail(&[0xff; 1366]), left_out(1, &"\u{fffd}".repeat(1365)));
    }

    #[test]
    fn the_marker_line_is_not_counted_in_the_bytes() {
        let line = letters(b'x', 5000);
        let kept = tail(line.as_bytes()).expect("an output");
        assert_eq!(
            kept.len(),
            format!("{MARKER} 1 earlier lines left out\n").len() + 4096
        );
    }
}
