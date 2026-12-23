use super::*;
use crate::excuse_entry::Entry;

const FM: &str = "+++\nversion = 2\n+++\n";
const H: &str = "a1b2c3d4e5f6";

fn text(body: &str) -> String {
    format!("{FM}{body}")
}

fn parse_text(text: &str) -> Document {
    match parse_document(text.as_bytes()) {
        Ok(document) => document,
        Err(err) => panic!("expected {text:?} to parse, got {err:?}"),
    }
}

fn parse(body: &str) -> Document {
    parse_text(&text(body))
}

fn error(bytes: &[u8]) -> DocumentError {
    match parse_document(bytes) {
        Err(err) => err,
        Ok(document) => panic!(
            "expected {:?} to fail, got {document:?}",
            String::from_utf8_lossy(bytes)
        ),
    }
}

fn line_errors(body: &str) -> Vec<LineError> {
    match error(text(body).as_bytes()) {
        DocumentError::InvalidLines(errors) => errors,
        err => panic!("expected {body:?} to have invalid lines, got {err:?}"),
    }
}

fn error_lines(body: &str) -> Vec<u32> {
    line_errors(body).iter().map(|e| e.line).collect()
}

fn entry(path: &str, range: (u32, u32), reason: &str) -> Entry {
    Entry::new(path, range, H, reason).unwrap()
}

fn commented(comments: &[&str], path: &str, range: (u32, u32), reason: &str) -> CommentedEntry {
    CommentedEntry {
        line: None,
        comments: comments.iter().map(|c| c.to_string()).collect(),
        entry: entry(path, range, reason),
    }
}

// The entries of a document without their line numbers, to compare them with
// entries built by hand.
fn unlined(document: &Document) -> Vec<CommentedEntry> {
    document
        .entries
        .iter()
        .cloned()
        .map(|entry| CommentedEntry {
            line: None,
            ..entry
        })
        .collect()
}

fn entry_lines(body: &str) -> Vec<Option<u32>> {
    parse(body).entries.iter().map(|entry| entry.line).collect()
}

fn plain(path: &str, range: (u32, u32), reason: &str) -> CommentedEntry {
    commented(&[], path, range, reason)
}

fn refs(document: &Document) -> Vec<(String, (u32, u32))> {
    document
        .entries
        .iter()
        .map(|e| (e.entry.path().to_string(), e.entry.range()))
        .collect()
}

fn written(body: &str) -> String {
    format_document(&parse(body))
}

fn written_body(body: &str) -> String {
    let written = written(body);
    match written.strip_prefix(FM) {
        Some(rest) => rest.to_string(),
        None => panic!("expected {written:?} to start with the frontmatter"),
    }
}

mod parsing {
    use super::*;

    #[test]
    fn frontmatter_alone() {
        let document = parse("");
        assert_eq!(document.frontmatter.raw, "version = 2\n");
        assert_eq!(document.frontmatter.config.version, 2);
        assert!(document.entries.is_empty());
        assert!(document.trailing_comments.is_empty());
    }

    #[test]
    fn frontmatter_without_final_newline() {
        let document = parse_text("+++\nversion = 2\n+++");
        assert!(document.entries.is_empty());
        assert!(document.trailing_comments.is_empty());
    }

    #[test]
    fn single_entry() {
        let document = parse("lib/a.ex:3 a1b2c3d4e5f6 Some reason\n");
        assert_eq!(
            unlined(&document),
            [plain("lib/a.ex", (3, 3), "Some reason")]
        );
        assert!(document.trailing_comments.is_empty());
    }

    #[test]
    fn last_line_without_newline() {
        let document = parse("lib/a.ex:3 a1b2c3d4e5f6 Some reason");
        assert_eq!(
            unlined(&document),
            [plain("lib/a.ex", (3, 3), "Some reason")]
        );
    }

    #[test]
    fn entries_are_kept_in_file_order() {
        let document =
            parse("b.ex:5 a1b2c3d4e5f6 r\na.ex:9 a1b2c3d4e5f6 r\na.ex:1-2 a1b2c3d4e5f6 r\n");
        assert_eq!(
            refs(&document),
            [
                ("b.ex".to_string(), (5, 5)),
                ("a.ex".to_string(), (9, 9)),
                ("a.ex".to_string(), (1, 2)),
            ]
        );
    }

    #[test]
    fn duplicate_and_overlapping_entries_are_kept() {
        let document = parse(
            "a.ex:1-5 a1b2c3d4e5f6 first\na.ex:1-5 a1b2c3d4e5f6 second\na.ex:3-9 a1b2c3d4e5f6 third\n",
        );
        assert_eq!(
            unlined(&document),
            [
                plain("a.ex", (1, 5), "first"),
                plain("a.ex", (1, 5), "second"),
                plain("a.ex", (3, 9), "third"),
            ]
        );
    }

    #[test]
    fn blank_lines_are_skipped() {
        let document = parse("\n\na.ex:1 a1b2c3d4e5f6 r\n\n  \t\nb.ex:1 a1b2c3d4e5f6 r\n\n\n");
        assert_eq!(
            unlined(&document),
            [plain("a.ex", (1, 1), "r"), plain("b.ex", (1, 1), "r")]
        );
        assert!(document.trailing_comments.is_empty());
    }

    #[test]
    fn body_of_blank_lines_only() {
        let document = parse("\n  \n\t\n");
        assert!(document.entries.is_empty());
        assert!(document.trailing_comments.is_empty());
    }

    #[test]
    fn entry_fields_are_normalized() {
        let document = parse(" \t\"a.ex\":+03-0004 \t a1b2c3d4e5f6 \t some   reason \t \n");
        assert_eq!(unlined(&document), [plain("a.ex", (3, 4), "some   reason")]);
    }

    #[test]
    fn frontmatter_is_read() {
        let document = parse_text(
            "+++\n# c\nversion = 2\nformat = \"lcov\"\nfoo = 1\n+++\na.ex:1 a1b2c3d4e5f6 r\n",
        );
        assert_eq!(
            document.frontmatter.raw,
            "# c\nversion = 2\nformat = \"lcov\"\nfoo = 1\n"
        );
        assert_eq!(document.frontmatter.unknown_keys, ["foo"]);
        assert_eq!(unlined(&document), [plain("a.ex", (1, 1), "r")]);
    }

    #[test]
    fn bom_is_accepted() {
        let document = parse_text("\u{feff}+++\nversion = 2\n+++\na.ex:1 a1b2c3d4e5f6 r\n");
        assert_eq!(unlined(&document), [plain("a.ex", (1, 1), "r")]);
    }

    #[test]
    fn delimiter_line_in_the_body_is_a_path() {
        assert_eq!(error_lines("a.ex:1 a1b2c3d4e5f6 r\n+++\n"), [5]);
        let document = parse("+++\n:1 a1b2c3d4e5f6 r\n");
        assert_eq!(unlined(&document), [plain("+++", (1, 1), "r")]);
    }
}

mod comments {
    use super::*;

    #[test]
    fn comment_is_attached_to_the_next_entry() {
        let document = parse("# why\na.ex:1 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [commented(&["# why"], "a.ex", (1, 1), "r")]
        );
        assert!(document.trailing_comments.is_empty());
    }

    #[test]
    fn several_comment_lines() {
        let document = parse("# one\n# two\n# three\na.ex:1 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [commented(
                &["# one", "# two", "# three"],
                "a.ex",
                (1, 1),
                "r"
            )]
        );
    }

    #[test]
    fn comment_only_belongs_to_the_entry_that_follows() {
        let document =
            parse("a.ex:1 a1b2c3d4e5f6 r\n# for b\nb.ex:1 a1b2c3d4e5f6 r\nc.ex:1 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [
                plain("a.ex", (1, 1), "r"),
                commented(&["# for b"], "b.ex", (1, 1), "r"),
                plain("c.ex", (1, 1), "r"),
            ]
        );
    }

    #[test]
    fn blank_lines_between_comments_do_not_split_them() {
        let document = parse("# header\n\n# one\n\n\n# two\na.ex:1 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [commented(
                &["# header", "# one", "# two"],
                "a.ex",
                (1, 1),
                "r"
            )]
        );
    }

    #[test]
    fn blank_line_between_comment_and_entry() {
        let document = parse("# why\n\n  \na.ex:1 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [commented(&["# why"], "a.ex", (1, 1), "r")]
        );
    }

    #[test]
    fn trailing_comments() {
        let document = parse("a.ex:1 a1b2c3d4e5f6 r\n# end\n# of file\n");
        assert_eq!(unlined(&document), [plain("a.ex", (1, 1), "r")]);
        assert_eq!(document.trailing_comments, ["# end", "# of file"]);
    }

    #[test]
    fn trailing_comments_separated_by_blank_lines() {
        let document = parse("a.ex:1 a1b2c3d4e5f6 r\n\n# end\n\n# of file\n\n");
        assert_eq!(document.trailing_comments, ["# end", "# of file"]);
    }

    #[test]
    fn trailing_comment_without_newline() {
        let document = parse("a.ex:1 a1b2c3d4e5f6 r\n# end");
        assert_eq!(document.trailing_comments, ["# end"]);
    }

    #[test]
    fn comments_without_entries_are_trailing() {
        let document = parse("# nothing excused yet\n\n# really\n");
        assert!(document.entries.is_empty());
        assert_eq!(
            document.trailing_comments,
            ["# nothing excused yet", "# really"]
        );
    }

    #[test]
    fn comment_indentation_is_dropped_and_trailing_whitespace_kept() {
        let document = parse("  \t# why  \t\na.ex:1 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [commented(&["# why  \t"], "a.ex", (1, 1), "r")]
        );
    }

    #[test]
    fn comment_that_looks_like_an_entry() {
        let document = parse("# a.ex:1 a1b2c3d4e5f6 r\nb.ex:1 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [commented(&["# a.ex:1 a1b2c3d4e5f6 r"], "b.ex", (1, 1), "r")]
        );
    }

    #[test]
    fn comments_are_not_attached_across_an_invalid_line() {
        assert_eq!(
            error_lines("# why\nnot an entry\na.ex:1 a1b2c3d4e5f6 r\n"),
            [5]
        );
    }
}

mod inherited_paths {
    use super::*;

    #[test]
    fn path_on_the_line_above() {
        let document = parse("lib/a.ex\n:3 a1b2c3d4e5f6 Some reason\n");
        assert_eq!(
            unlined(&document),
            [plain("lib/a.ex", (3, 3), "Some reason")]
        );
        assert!(document.trailing_comments.is_empty());
    }

    #[test]
    fn entries_share_the_path_above_them() {
        let document = parse(
            "a.ex\n:1 a1b2c3d4e5f6 one\n:2-3 a1b2c3d4e5f6 two\n\nb.ex\n:4 a1b2c3d4e5f6 three\n:5 a1b2c3d4e5f6 four\n",
        );
        assert_eq!(
            unlined(&document),
            [
                plain("a.ex", (1, 1), "one"),
                plain("a.ex", (2, 3), "two"),
                plain("b.ex", (4, 4), "three"),
                plain("b.ex", (5, 5), "four"),
            ]
        );
    }

    #[test]
    fn path_written_on_the_line_of_an_entry_is_shared_too() {
        let document = parse(
            "a.ex:1 a1b2c3d4e5f6 one\n:2 a1b2c3d4e5f6 two\nb.ex :3 a1b2c3d4e5f6 three\n:4 a1b2c3d4e5f6 four\n",
        );
        assert_eq!(
            unlined(&document),
            [
                plain("a.ex", (1, 1), "one"),
                plain("a.ex", (2, 2), "two"),
                plain("b.ex", (3, 3), "three"),
                plain("b.ex", (4, 4), "four"),
            ]
        );
    }

    #[test]
    fn entry_with_its_path_in_the_middle_of_a_group() {
        let document = parse(
            "a.ex\n:1 a1b2c3d4e5f6 one\nb.ex:2 a1b2c3d4e5f6 two\n:3 a1b2c3d4e5f6 three\na.ex:4 a1b2c3d4e5f6 four\n",
        );
        assert_eq!(
            unlined(&document),
            [
                plain("a.ex", (1, 1), "one"),
                plain("b.ex", (2, 2), "two"),
                plain("b.ex", (3, 3), "three"),
                plain("a.ex", (4, 4), "four"),
            ]
        );
    }

    #[test]
    fn same_path_written_several_times() {
        let document = parse(
            "a.ex\n:1 a1b2c3d4e5f6 one\na.ex\n:2 a1b2c3d4e5f6 two\nb.ex\n:1 a1b2c3d4e5f6 r\na.ex\n:3 a1b2c3d4e5f6 three\n",
        );
        assert_eq!(
            refs(&document),
            [
                ("a.ex".to_string(), (1, 1)),
                ("a.ex".to_string(), (2, 2)),
                ("b.ex".to_string(), (1, 1)),
                ("a.ex".to_string(), (3, 3)),
            ]
        );
    }

    #[test]
    fn quoted_path_is_shared() {
        let document = parse(
            "\"docs/my \\\"file\\\".ex\"\n:1 a1b2c3d4e5f6 one\n:2 a1b2c3d4e5f6 two\n\"a:3\"\n:4 a1b2c3d4e5f6 three\n",
        );
        assert_eq!(
            unlined(&document),
            [
                plain("docs/my \"file\".ex", (1, 1), "one"),
                plain("docs/my \"file\".ex", (2, 2), "two"),
                plain("a:3", (4, 4), "three"),
            ]
        );
    }

    #[test]
    fn path_is_shared_as_written() {
        let document = parse("./lib/x/../a.ex\n:1 a1b2c3d4e5f6 r\n:2 a1b2c3d4e5f6 r\n");
        assert_eq!(
            refs(&document),
            [
                ("./lib/x/../a.ex".to_string(), (1, 1)),
                ("./lib/x/../a.ex".to_string(), (2, 2)),
            ]
        );
    }

    #[test]
    fn blank_lines_between_a_path_and_its_entries() {
        let document = parse(
            "\na.ex\n\n  \t\n:1 a1b2c3d4e5f6 one\n\n\n:2 a1b2c3d4e5f6 two\n\nb.ex\n\n:3 a1b2c3d4e5f6 three\n",
        );
        assert_eq!(
            unlined(&document),
            [
                plain("a.ex", (1, 1), "one"),
                plain("a.ex", (2, 2), "two"),
                plain("b.ex", (3, 3), "three"),
            ]
        );
    }

    #[test]
    fn indentation_and_spacing() {
        let document =
            parse("  a.ex \t \n\t:1    a1b2c3d4e5f6\tone\n    :+02-0003 a1b2c3d4e5f6   two  \n");
        assert_eq!(
            unlined(&document),
            [plain("a.ex", (1, 1), "one"), plain("a.ex", (2, 3), "two")]
        );
    }

    #[test]
    fn crlf_lines() {
        let document = parse_text(
            "+++\r\nversion = 2\r\n+++\r\n\r\na.ex\r\n# why\r\n:1 a1b2c3d4e5f6 one\r\n\r\n:2 a1b2c3d4e5f6 two\r\n",
        );
        assert_eq!(
            unlined(&document),
            [
                commented(&["# why"], "a.ex", (1, 1), "one"),
                plain("a.ex", (2, 2), "two")
            ]
        );
    }

    #[test]
    fn last_entry_without_newline() {
        let document = parse("a.ex\n:1 a1b2c3d4e5f6 one\n:2 a1b2c3d4e5f6 two");
        assert_eq!(
            unlined(&document),
            [plain("a.ex", (1, 1), "one"), plain("a.ex", (2, 2), "two")]
        );
    }

    #[test]
    fn version_1_files_are_read_by_the_same_rules() {
        let document = parse_text(
            "+++\nversion = 1\n+++\na.ex:1 a1b2c3d4e5f6 one\n:2 a1b2c3d4e5f6 two\nb.ex\n# why\n:3 a1b2c3d4e5f6 three\n",
        );
        assert_eq!(document.frontmatter.config.version, 1);
        assert_eq!(
            unlined(&document),
            [
                plain("a.ex", (1, 1), "one"),
                plain("a.ex", (2, 2), "two"),
                commented(&["# why"], "b.ex", (3, 3), "three"),
            ]
        );
    }

    #[test]
    fn line_of_an_entry_is_the_line_of_its_colon() {
        assert_eq!(
            entry_lines(
                "\na.ex\n# why\n\n:1 a1b2c3d4e5f6 r\n:2 a1b2c3d4e5f6 r\n\n# more\n:3 a1b2c3d4e5f6 r\nb.ex:1 a1b2c3d4e5f6 r\n"
            ),
            [Some(8), Some(9), Some(12), Some(13)]
        );
    }
}

mod comments_of_grouped_entries {
    use super::*;

    #[test]
    fn comment_between_a_path_and_its_colon() {
        let document = parse("a.ex\n# why\n:1 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [commented(&["# why"], "a.ex", (1, 1), "r")]
        );
        assert!(document.trailing_comments.is_empty());
    }

    #[test]
    fn comments_above_and_below_the_path_are_kept_in_order() {
        let document = parse(
            "# one\n\n# two\na.ex\n\n  # three\n\n# four\n:1 a1b2c3d4e5f6 r\n:2 a1b2c3d4e5f6 r\n",
        );
        assert_eq!(
            unlined(&document),
            [
                commented(
                    &["# one", "# two", "# three", "# four"],
                    "a.ex",
                    (1, 1),
                    "r"
                ),
                plain("a.ex", (2, 2), "r"),
            ]
        );
    }

    #[test]
    fn comment_between_two_entries_of_a_path() {
        let document = parse("a.ex\n:1 a1b2c3d4e5f6 r\n# about 2\n:2 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [
                plain("a.ex", (1, 1), "r"),
                commented(&["# about 2"], "a.ex", (2, 2), "r"),
            ]
        );
    }

    #[test]
    fn comment_that_looks_like_a_path_or_like_lines() {
        let document = parse("a.ex\n# b.ex\n# :9 a1b2c3d4e5f6 r\n:1 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [commented(
                &["# b.ex", "# :9 a1b2c3d4e5f6 r"],
                "a.ex",
                (1, 1),
                "r"
            )]
        );
    }

    #[test]
    fn trailing_comments_after_a_group() {
        let document = parse("a.ex\n:1 a1b2c3d4e5f6 r\n\n# end\n");
        assert_eq!(unlined(&document), [plain("a.ex", (1, 1), "r")]);
        assert_eq!(document.trailing_comments, ["# end"]);
    }
}

mod errors_of_grouped_entries {
    use super::*;

    // The errors of a body, as `line: message`.
    fn messages(body: &str) -> Vec<String> {
        line_errors(body)
            .iter()
            .map(|error| format!("{}: {}", error.line, error.error))
            .collect()
    }

    const MALFORMED: &str = "invalid range: expected `path:line` or `path:start-end`";

    #[test]
    fn path_at_the_end_of_the_file() {
        assert_eq!(messages("a.ex\n"), ["4: missing range"]);
        assert_eq!(messages("a.ex"), ["4: missing range"]);
        assert_eq!(
            messages("a.ex:1 a1b2c3d4e5f6 r\n\nb.ex\n\n# end\n\n"),
            ["6: missing range"]
        );
    }

    #[test]
    fn path_followed_by_another_path() {
        assert_eq!(
            messages("a.ex\nb.ex\n:1 a1b2c3d4e5f6 r\n"),
            ["4: missing range"]
        );
        assert_eq!(
            messages("a.ex\n\n# why\nb.ex:1 a1b2c3d4e5f6 r\n"),
            ["4: missing range"]
        );
        assert_eq!(
            messages("a.ex\nb.ex :1 a1b2c3d4e5f6 r\n"),
            ["4: missing range"]
        );
        assert_eq!(
            messages("a.ex\na.ex\n:1 a1b2c3d4e5f6 r\n"),
            ["4: missing range"]
        );
    }

    #[test]
    fn several_paths_in_a_row() {
        assert_eq!(
            messages("a.ex\nb.ex\nc.ex\n"),
            ["4: missing range", "5: missing range", "6: missing range"]
        );
    }

    #[test]
    fn path_after_the_last_entry_of_its_own_group() {
        assert_eq!(
            messages("a.ex\n:1 a1b2c3d4e5f6 r\na.ex\n"),
            ["6: missing range"]
        );
    }

    #[test]
    fn entries_before_any_path() {
        assert_eq!(
            messages(":1 a1b2c3d4e5f6 r\n# why\n:2 a1b2c3d4e5f6 r\na.ex\n:3 a1b2c3d4e5f6 r\n"),
            ["4: missing path", "6: missing path"]
        );
    }

    #[test]
    fn hash_and_reason_are_never_on_another_line() {
        assert_eq!(
            messages("a.ex\n:1\na1b2c3d4e5f6 r\n"),
            ["5: missing hash".to_string(), format!("6: {MALFORMED}")]
        );
        assert_eq!(
            messages("a.ex\n:1 a1b2c3d4e5f6\nr\n"),
            ["5: missing reason", "6: missing range"]
        );
        assert_eq!(
            messages("a.ex\n:1 a1b2c3d4e5f6\n  some reason\n"),
            ["5: missing reason".to_string(), format!("6: {MALFORMED}")]
        );
    }

    #[test]
    fn path_is_never_read_as_a_reason() {
        assert_eq!(
            messages("a.ex\n:1 a1b2c3d4e5f6\nb.ex\n:2 a1b2c3d4e5f6 r\n"),
            ["5: missing reason"]
        );
        assert_eq!(
            messages("a.ex\n:1 a1b2c3d4e5f6\nb.ex:2 a1b2c3d4e5f6 r\n"),
            ["5: missing reason"]
        );
    }

    #[test]
    fn colon_and_lines_are_on_the_same_line() {
        assert_eq!(
            messages("a.ex:\n1 a1b2c3d4e5f6 r\n"),
            [
                "4: invalid range: invalid line number".to_string(),
                format!("5: {MALFORMED}")
            ]
        );
        assert_eq!(
            messages("a.ex\n:\n:2 a1b2c3d4e5f6 r\n"),
            ["5: invalid range: invalid line number"]
        );
    }

    #[test]
    fn fields_of_an_entry_below_its_path() {
        assert_eq!(
            messages(
                "a.ex\n:0 a1b2c3d4e5f6 r\n:3-2 a1b2c3d4e5f6 r\n:x a1b2c3d4e5f6 r\n:1 xyz r\n:1\n:1 a1b2c3d4e5f6\n:9 a1b2c3d4e5f6 r\n"
            ),
            [
                "5: invalid range: invalid line number",
                "6: invalid range: the end is before the start",
                "7: invalid range: invalid line number",
                "8: invalid hash: \"xyz\"",
                "9: missing hash",
                "10: missing reason",
            ]
        );
    }

    #[test]
    fn invalid_entry_gives_its_path_to_the_entries_below() {
        for line in [
            "a.ex:0 a1b2c3d4e5f6 r",
            "a.ex:1 xyz r",
            "a.ex:1",
            "a.ex: a1b2c3d4e5f6 r",
            "a.ex a1b2c3d4e5f6 r",
            "a.ex # why",
        ] {
            assert_eq!(
                error_lines(&format!("{line}\n:2 a1b2c3d4e5f6 r\n:3 xyz r\n")),
                [4, 6],
                "line {line:?}"
            );
        }
    }

    #[test]
    fn path_missing_its_quotes_is_an_error_of_every_entry_that_has_it() {
        assert_eq!(
            messages(
                "a#b.ex\n:1 a1b2c3d4e5f6 r\n:2 a1b2c3d4e5f6 r\n\n:3 a1b2c3d4e5f6 r\nc.ex\n:4 a1b2c3d4e5f6 r\n"
            ),
            [
                "4: path must be quoted: \"a#b.ex\"",
                "6: path must be quoted: \"a#b.ex\"",
                "8: path must be quoted: \"a#b.ex\"",
            ]
        );
        assert_eq!(
            messages("a#b.ex:1 a1b2c3d4e5f6 r\n:2 a1b2c3d4e5f6 r\n"),
            [
                "4: path must be quoted: \"a#b.ex\"",
                "5: path must be quoted: \"a#b.ex\"",
            ]
        );
    }

    #[test]
    fn badly_quoted_path_is_an_error_of_every_entry_that_has_it() {
        for path in ["\"a.ex", "\"\"", "\"a\\e\"", "\"a\"b.ex"] {
            assert_eq!(
                messages(&format!(
                    "{path}\n:1 a1b2c3d4e5f6 r\n:2 a1b2c3d4e5f6 r\nc.ex\n:3 a1b2c3d4e5f6 r\n"
                )),
                [format!("4: {MALFORMED}"), format!("6: {MALFORMED}")],
                "path {path:?}"
            );
        }
    }

    #[test]
    fn entry_with_an_invalid_path_has_one_error() {
        assert_eq!(
            messages("a#b.ex\n:0 xyz\n:1 xyz\n"),
            [
                "4: path must be quoted: \"a#b.ex\"",
                "6: path must be quoted: \"a#b.ex\"",
            ]
        );
        assert_eq!(
            messages("a#b.ex\nc.ex:1 a1b2c3d4e5f6 r\n"),
            ["4: path must be quoted: \"a#b.ex\""]
        );
    }

    #[test]
    fn invalid_path_is_reported_before_invalid_lines() {
        assert_eq!(
            messages("a#b.ex:0 a1b2c3d4e5f6 r\n:0 a1b2c3d4e5f6 r\n"),
            [
                "4: path must be quoted: \"a#b.ex\"",
                "5: path must be quoted: \"a#b.ex\"",
            ]
        );
    }

    #[test]
    fn text_after_a_path_is_reported_before_its_missing_quotes() {
        assert_eq!(
            messages("a#b.ex # why\n:1 a1b2c3d4e5f6 r\n"),
            [
                format!("4: {MALFORMED}"),
                "5: path must be quoted: \"a#b.ex\"".to_string(),
            ]
        );
    }

    #[test]
    fn unquoted_path_with_a_colon_separated_from_its_lines() {
        for path in ["a:b.ex", "a.ex:3", "C:/a.ex"] {
            assert_eq!(
                messages(&format!("{path} :5 a1b2c3d4e5f6 r\n:6 a1b2c3d4e5f6 r\n")),
                [
                    format!("4: path must be quoted: {path:?}"),
                    format!("5: path must be quoted: {path:?}"),
                ],
                "path {path:?}"
            );
        }
    }

    #[test]
    fn second_colon_does_not_extend_the_path_above() {
        for lines in [":3:4", "::4", ":3:", ":b.ex:4"] {
            assert_eq!(
                messages(&format!("a.ex\n{lines} a1b2c3d4e5f6 r\n")),
                [format!("5: {MALFORMED}")],
                "lines {lines:?}"
            );
        }
        assert_eq!(
            messages("a.ex :3:4 a1b2c3d4e5f6 r\n"),
            [format!("4: {MALFORMED}")]
        );
    }

    #[test]
    fn errors_are_in_the_order_of_their_lines() {
        assert_eq!(
            messages(
                ":1 a1b2c3d4e5f6 r\na.ex\n\n# why\nb.ex:1 xyz r\n:2\nc.ex\nnot an entry\nd.ex\n"
            ),
            [
                "4: missing path".to_string(),
                "5: missing range".to_string(),
                "8: invalid hash: \"xyz\"".to_string(),
                "9: missing hash".to_string(),
                "10: missing range".to_string(),
                format!("11: {MALFORMED}"),
                "12: missing range".to_string(),
            ]
        );
    }

    #[test]
    fn git_conflict_markers() {
        assert_eq!(
            messages(
                "a.ex\n<<<<<<< HEAD\n:1 a1b2c3d4e5f6 ours\n=======\n:2 a1b2c3d4e5f6 theirs\n>>>>>>> branch\n"
            ),
            [
                "4: missing range".to_string(),
                format!("5: {MALFORMED}"),
                format!("9: {MALFORMED}"),
            ]
        );
    }

    #[test]
    fn line_numbers_in_a_version_1_file() {
        match error(b"+++\nversion = 1\n# c\n+++\n\na.ex\n") {
            DocumentError::InvalidLines(errors) => {
                assert_eq!(errors.iter().map(|e| e.line).collect::<Vec<_>>(), [6])
            }
            err => panic!("expected invalid lines, got {err:?}"),
        }
    }
}

mod line_endings {
    use super::*;

    #[test]
    fn crlf_file() {
        let document = parse_text(
            "+++\r\nversion = 2\r\n+++\r\n# why\r\na.ex:1 a1b2c3d4e5f6 Some reason\r\n\r\n# end\r\n",
        );
        assert_eq!(document.frontmatter.raw, "version = 2\n");
        assert_eq!(
            unlined(&document),
            [commented(&["# why"], "a.ex", (1, 1), "Some reason")]
        );
        assert_eq!(document.trailing_comments, ["# end"]);
    }

    #[test]
    fn mixed_line_endings() {
        let document = parse("# one\r\n# two\na.ex:1 a1b2c3d4e5f6 r\r\nb.ex:1 a1b2c3d4e5f6 r\n");
        assert_eq!(
            unlined(&document),
            [
                commented(&["# one", "# two"], "a.ex", (1, 1), "r"),
                plain("b.ex", (1, 1), "r")
            ]
        );
    }

    #[test]
    fn crlf_last_line_without_final_newline() {
        let document = parse("# why\r\na.ex:1 a1b2c3d4e5f6 r");
        assert_eq!(
            unlined(&document),
            [commented(&["# why"], "a.ex", (1, 1), "r")]
        );
    }

    #[test]
    fn carriage_returns_ending_the_file_are_dropped() {
        let document = parse("a.ex:1 a1b2c3d4e5f6 r\r\n# end\r");
        assert_eq!(unlined(&document), [plain("a.ex", (1, 1), "r")]);
        assert_eq!(document.trailing_comments, ["# end"]);

        let document = parse("a.ex:1 a1b2c3d4e5f6 r\n# end \r\r");
        assert_eq!(document.trailing_comments, ["# end "]);
    }

    #[test]
    fn line_holding_only_carriage_returns_is_blank() {
        let document = parse("a.ex:1 a1b2c3d4e5f6 r\n\r");
        assert_eq!(unlined(&document), [plain("a.ex", (1, 1), "r")]);
        assert!(document.trailing_comments.is_empty());

        let document = parse("\r\r\n# c\n \r\r\na.ex:1 a1b2c3d4e5f6 r\n\r\r");
        assert_eq!(
            unlined(&document),
            [commented(&["# c"], "a.ex", (1, 1), "r")]
        );
    }

    #[test]
    fn comment_with_a_carriage_return_inside_is_written_back_the_same() {
        let body = "# one\r# still one\na.ex:1 a1b2c3d4e5f6 r\n";
        let once = written(body);
        assert_eq!(
            once,
            "+++\nversion = 2\n+++\n\na.ex\n# one\r# still one\n:1         a1b2c3d4e5f6 r\n"
        );
        let reparsed = parse_text(&once);
        let original = parse(body);
        assert_eq!(unlined(&reparsed), unlined(&original));
        assert_eq!(reparsed.frontmatter, original.frontmatter);
        assert_eq!(reparsed.trailing_comments, original.trailing_comments);
        assert_eq!(format_document(&reparsed), once);
    }

    #[test]
    fn comments_never_end_with_a_carriage_return_when_written() {
        for body in ["# end\r", "# end\r\r\n", "# c\r\r\na.ex:1 a1b2c3d4e5f6 r\r"] {
            let once = written(body);
            assert!(!once.contains("\r"), "{body:?} was written as {once:?}");
            assert_eq!(format_document(&parse_text(&once)), once, "body {body:?}");
        }
    }

    #[test]
    fn blank_crlf_lines() {
        let document = parse("\r\n  \r\na.ex:1 a1b2c3d4e5f6 r\r\n\r\n");
        assert_eq!(unlined(&document), [plain("a.ex", (1, 1), "r")]);
    }

    #[test]
    fn lone_carriage_return_does_not_split_lines() {
        let document = parse("# one\r# still one\na.ex:1 a1b2c3d4e5f6 a\rb\n");
        assert_eq!(
            unlined(&document),
            [commented(&["# one\r# still one"], "a.ex", (1, 1), "a b")]
        );
    }

    #[test]
    fn carriage_returns_before_the_line_ending_are_dropped() {
        let document = parse("# why \r\r\na.ex:1 a1b2c3d4e5f6 r\r\r\n# end\t\r\r\r\n");
        assert_eq!(
            unlined(&document),
            [commented(&["# why "], "a.ex", (1, 1), "r")]
        );
        assert_eq!(document.trailing_comments, ["# end\t"]);
    }
}

mod errors {
    use super::*;

    #[test]
    fn invalid_utf8() {
        assert!(matches!(error(b"\xff\xfe"), DocumentError::NotUtf8));
        assert!(matches!(
            error(b"+++\nversion = 2\n+++\ncaf\xe9.ex:1 a1b2c3d4e5f6 r\n"),
            DocumentError::NotUtf8
        ));
        assert!(matches!(
            error(b"+++\nversion = 2\n# caf\xe9\n+++\n"),
            DocumentError::NotUtf8
        ));
        assert!(matches!(
            error(b"+++\nversion = 2\n+++\n# \xe6\x97\n"),
            DocumentError::NotUtf8
        ));
    }

    #[test]
    fn invalid_utf8_is_reported_before_the_frontmatter() {
        assert!(matches!(
            error(b"no frontmatter \xff\n"),
            DocumentError::NotUtf8
        ));
    }

    #[test]
    fn empty_file() {
        assert!(matches!(
            error(b""),
            DocumentError::Frontmatter(FrontmatterError::Missing)
        ));
    }

    #[test]
    fn frontmatter_errors() {
        assert!(matches!(
            error(b"a.ex:1 a1b2c3d4e5f6 r\n"),
            DocumentError::Frontmatter(FrontmatterError::Missing)
        ));
        assert!(matches!(
            error(b"+++\nversion = 2\na.ex:1 a1b2c3d4e5f6 r\n"),
            DocumentError::Frontmatter(FrontmatterError::Unclosed)
        ));
        assert!(matches!(
            error(b"+++\n+++\na.ex:1 a1b2c3d4e5f6 r\n"),
            DocumentError::Frontmatter(FrontmatterError::MissingVersion)
        ));
        assert!(matches!(
            error(b"+++\nversion = 3\n+++\n"),
            DocumentError::Frontmatter(FrontmatterError::UnsupportedVersion(3))
        ));
    }

    #[test]
    fn frontmatter_error_is_reported_before_invalid_lines() {
        assert!(matches!(
            error(b"+++\nversion = 3\n+++\nnot an entry\n"),
            DocumentError::Frontmatter(FrontmatterError::UnsupportedVersion(3))
        ));
    }

    #[test]
    fn invalid_line_carries_its_line_number_and_error() {
        let errors = line_errors("a.ex:1 a1b2c3d4e5f6 r\nb.ex:1 nothash r\n");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, 5);
        assert!(matches!(&errors[0].error, EntryError::InvalidHash(hash) if hash == "nothash"));
    }

    #[test]
    fn first_body_line_is_numbered_after_the_frontmatter() {
        assert_eq!(error_lines("oops\n"), [4]);
    }

    #[test]
    fn line_numbers_count_blank_and_comment_lines() {
        assert_eq!(error_lines("\n# c\n\n  \noops\n"), [8]);
    }

    #[test]
    fn line_numbers_count_the_lines_of_a_longer_frontmatter() {
        let text =
            "+++\n# c\n\nversion = 2\nnote = '''\n+++\n'''\n+++\na.ex:1 a1b2c3d4e5f6 r\noops\n";
        match error(text.as_bytes()) {
            DocumentError::InvalidLines(errors) => {
                assert_eq!(errors.iter().map(|e| e.line).collect::<Vec<_>>(), [10])
            }
            err => panic!("expected invalid lines, got {err:?}"),
        }
    }

    #[test]
    fn line_numbers_in_a_crlf_file() {
        let text = "+++\r\nversion = 2\r\n+++\r\n\r\na.ex:1 a1b2c3d4e5f6 r\r\noops\r\n";
        match error(text.as_bytes()) {
            DocumentError::InvalidLines(errors) => {
                assert_eq!(errors.iter().map(|e| e.line).collect::<Vec<_>>(), [6])
            }
            err => panic!("expected invalid lines, got {err:?}"),
        }
    }

    #[test]
    fn line_numbers_with_a_bom() {
        match error("\u{feff}+++\nversion = 2\n+++\noops\n".as_bytes()) {
            DocumentError::InvalidLines(errors) => {
                assert_eq!(errors.iter().map(|e| e.line).collect::<Vec<_>>(), [4])
            }
            err => panic!("expected invalid lines, got {err:?}"),
        }
    }

    #[test]
    fn last_line_without_newline_is_checked() {
        assert_eq!(error_lines("a.ex:1 a1b2c3d4e5f6 r\noops"), [5]);
    }

    #[test]
    fn every_invalid_line_is_reported_in_file_order() {
        let errors = line_errors(
            "a.ex a1b2c3d4e5f6 r\nb.ex:1 a1b2c3d4e5f6 r\n# c\nc.ex:1 XYZ r\n\nd.ex:1 a1b2c3d4e5f6\ne:f.ex:1 a1b2c3d4e5f6 r\ng.ex:1\n",
        );
        assert_eq!(
            errors.iter().map(|e| e.line).collect::<Vec<_>>(),
            [4, 7, 9, 10, 11]
        );
        assert!(matches!(errors[0].error, EntryError::InvalidRange(_)));
        assert!(matches!(errors[1].error, EntryError::InvalidHash(_)));
        assert!(matches!(errors[2].error, EntryError::MissingReason));
        assert!(matches!(errors[3].error, EntryError::PathNeedsQuotes(_)));
        assert!(matches!(errors[4].error, EntryError::MissingHash));
    }

    #[test]
    fn many_invalid_lines_are_all_reported() {
        let body: String = (0..500).map(|i| format!("bad line {i}\n")).collect();
        let lines = error_lines(&body);
        assert_eq!(lines.len(), 500);
        assert_eq!(lines[0], 4);
        assert_eq!(lines[499], 503);
    }
}

mod writing {
    use super::*;

    #[test]
    fn frontmatter_alone() {
        assert_eq!(written(""), FM);
        assert_eq!(written("\n\n  \n"), FM);
    }

    #[test]
    fn blank_line_after_the_frontmatter() {
        assert_eq!(
            written("a.ex:1 a1b2c3d4e5f6 r\n"),
            "+++\nversion = 2\n+++\n\na.ex\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn blank_line_before_each_path() {
        assert_eq!(
            written_body(
                "a.ex:1 a1b2c3d4e5f6 r\n\n\nb.ex:1 a1b2c3d4e5f6 r\n\nc.ex:1 a1b2c3d4e5f6 r\n"
            ),
            "\na.ex\n:1         a1b2c3d4e5f6 r\n\nb.ex\n:1         a1b2c3d4e5f6 r\n\nc.ex\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn final_newline_is_added() {
        assert_eq!(
            written_body("a.ex:1 a1b2c3d4e5f6 r"),
            "\na.ex\n:1         a1b2c3d4e5f6 r\n"
        );
        assert_eq!(
            written_body("a.ex:1 a1b2c3d4e5f6 r\n# end"),
            "\na.ex\n:1         a1b2c3d4e5f6 r\n\n# end\n"
        );
    }

    #[test]
    fn single_blank_line_before_the_comments_of_the_first_entry() {
        assert_eq!(
            written_body("# why\na.ex:1 a1b2c3d4e5f6 r\n"),
            "\na.ex\n# why\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn blank_line_before_the_comments_of_an_entry() {
        assert_eq!(
            written_body(
                "a.ex:1 a1b2c3d4e5f6 r\n# one\n# two\nb.ex:1 a1b2c3d4e5f6 r\nc.ex:1 a1b2c3d4e5f6 r\n"
            ),
            "\na.ex\n:1         a1b2c3d4e5f6 r\n\nb.ex\n# one\n# two\n:1         a1b2c3d4e5f6 r\n\nc.ex\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn blank_lines_inside_comments_are_not_written() {
        assert_eq!(
            written_body("# header\n\n# one\n\n# two\n\na.ex:1 a1b2c3d4e5f6 r\n"),
            "\na.ex\n# header\n# one\n# two\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn blank_line_before_trailing_comments() {
        assert_eq!(
            written_body("a.ex:1 a1b2c3d4e5f6 r\n# end\n\n# of file\n"),
            "\na.ex\n:1         a1b2c3d4e5f6 r\n\n# end\n# of file\n"
        );
    }

    #[test]
    fn comments_without_entries() {
        assert_eq!(written_body("# nothing yet\n"), "\n# nothing yet\n");
        assert_eq!(written_body("\n\n# a\n\n# b\n\n"), "\n# a\n# b\n");
    }

    #[test]
    fn comments_are_written_as_kept() {
        assert_eq!(
            written_body("   # why  \t\na.ex:1 a1b2c3d4e5f6 r\n"),
            "\na.ex\n# why  \t\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn entries_are_written_normalized() {
        assert_eq!(
            written_body(
                " \t\"a.ex\":+03-0004 \t a1b2c3d4e5f6 \t some   reason \t \n\"my file.ex\":7-7   a1b2c3d4e5f6 r\n"
            ),
            "\na.ex\n:3-4       a1b2c3d4e5f6 some   reason\n\n\"my file.ex\"\n:7         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn frontmatter_is_written_as_read() {
        let text = "+++\n# c\n\nversion   =   2\nfoo = '''\n+++\n'''\n+++\na.ex:1 a1b2c3d4e5f6 r\n";
        assert_eq!(
            format_document(&parse_text(text)),
            "+++\n# c\n\nversion   =   2\nfoo = '''\n+++\n'''\n+++\n\na.ex\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn crlf_and_bom_are_not_written() {
        let text =
            "\u{feff}+++\r\nversion = 2\r\n+++\r\n# why\r\na.ex:1 a1b2c3d4e5f6 r\r\n\r\n# end\r\n";
        assert_eq!(
            format_document(&parse_text(text)),
            "+++\nversion = 2\n+++\n\na.ex\n# why\n:1         a1b2c3d4e5f6 r\n\n# end\n"
        );
    }

    #[test]
    fn duplicate_entries_are_all_written() {
        assert_eq!(
            written_body("a.ex:1 a1b2c3d4e5f6 r\na.ex:1 a1b2c3d4e5f6 r\n"),
            "\na.ex\n:1         a1b2c3d4e5f6 r\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn document_built_in_memory() {
        let mut document = parse("");
        document.entries.push(plain("b.ex", (2, 3), "second"));
        document
            .entries
            .push(commented(&["# why"], "a.ex", (1, 1), "first"));
        document.trailing_comments.push("# end".to_string());
        assert_eq!(
            format_document(&document),
            "+++\nversion = 2\n+++\n\na.ex\n# why\n:1         a1b2c3d4e5f6 first\n\nb.ex\n:2-3       a1b2c3d4e5f6 second\n\n# end\n"
        );
    }

    #[test]
    fn writing_does_not_change_the_document() {
        let document = parse("b.ex:1 a1b2c3d4e5f6 r\na.ex:1 a1b2c3d4e5f6 r\n");
        let before = document.clone();
        let _ = format_document(&document);
        assert_eq!(document, before);
    }
}

mod writing_groups {
    use super::*;

    #[test]
    fn entries_of_a_path_follow_each_other() {
        assert_eq!(
            written_body(
                "b.ex:7 a1b2c3d4e5f6 r\na.ex:10-14 a1b2c3d4e5f6 second\n\n\na.ex:3 a1b2c3d4e5f6 first\na.ex:12345-12399 a1b2c3d4e5f6 third\n"
            ),
            "\na.ex\n:3         a1b2c3d4e5f6 first\n:10-14     a1b2c3d4e5f6 second\n:12345-12399 a1b2c3d4e5f6 third\n\nb.ex\n:7         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn groups_of_the_same_path_are_merged() {
        assert_eq!(
            written_body(
                "a.ex\n:9 a1b2c3d4e5f6 r\n\nb.ex\n:1 a1b2c3d4e5f6 r\n\na.ex\n:2 a1b2c3d4e5f6 r\n\n\"a.ex\":5 a1b2c3d4e5f6 r\n"
            ),
            "\na.ex\n:2         a1b2c3d4e5f6 r\n:5         a1b2c3d4e5f6 r\n:9         a1b2c3d4e5f6 r\n\nb.ex\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn spellings_of_a_path_are_separate_groups() {
        assert_eq!(
            written_body("a.ex:1 a1b2c3d4e5f6 r\n./a.ex:2 a1b2c3d4e5f6 r\na.ex:3 a1b2c3d4e5f6 r\n"),
            "\n./a.ex\n:2         a1b2c3d4e5f6 r\n\na.ex\n:1         a1b2c3d4e5f6 r\n:3         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn comments_inside_a_group() {
        assert_eq!(
            written_body(
                "# about 1\na.ex\n:1 a1b2c3d4e5f6 r\n# about 2\n# again\n:2 a1b2c3d4e5f6 r\n:3 a1b2c3d4e5f6 r\n# about b\nb.ex:1 a1b2c3d4e5f6 r\n# end\n"
            ),
            "\na.ex\n# about 1\n:1         a1b2c3d4e5f6 r\n\n# about 2\n# again\n:2         a1b2c3d4e5f6 r\n:3         a1b2c3d4e5f6 r\n\nb.ex\n# about b\n:1         a1b2c3d4e5f6 r\n\n# end\n"
        );
    }

    #[test]
    fn comment_stays_with_its_entry_when_another_sorts_before_it() {
        assert_eq!(
            written_body("a.ex\n# about 9\n:9 a1b2c3d4e5f6 r\n:2 a1b2c3d4e5f6 r\n"),
            "\na.ex\n:2         a1b2c3d4e5f6 r\n\n# about 9\n:9         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn version_1_file_is_written_in_version_2() {
        assert_eq!(
            format_document(&parse_text(
                "+++\n# c\nversion = 1 # format\nformat = \"lcov\"\n+++\n\n# why\nb.ex:1 a1b2c3d4e5f6 r\na.ex:2 a1b2c3d4e5f6 r\na.ex:1 a1b2c3d4e5f6 r\n"
            )),
            "+++\n# c\nversion = 2 # format\nformat = \"lcov\"\n+++\n\na.ex\n:1         a1b2c3d4e5f6 r\n:2         a1b2c3d4e5f6 r\n\nb.ex\n# why\n:1         a1b2c3d4e5f6 r\n"
        );
        assert_eq!(
            format_document(&parse_text("+++\nversion = 1\n+++\n")),
            "+++\nversion = 2\n+++\n"
        );
    }
}

mod sorting {
    use super::*;

    // The ranges of the written entries, each with the path written above it.
    fn written_refs(body: &str) -> Vec<String> {
        let mut path = "";
        let mut refs = Vec::new();
        let text = written_body(body);
        for line in text.lines() {
            if line.starts_with(':') {
                refs.push(format!("{path}{}", line.split(' ').next().unwrap()));
            } else if !line.is_empty() && !line.starts_with('#') {
                path = line;
            }
        }
        refs
    }

    fn body_of(refs: &[&str]) -> String {
        refs.iter()
            .map(|r| format!("{r} a1b2c3d4e5f6 r\n"))
            .collect()
    }

    fn assert_sorted(input: &[&str], expected: &[&str]) {
        assert_eq!(written_refs(&body_of(input)), expected, "input {input:?}");
    }

    #[test]
    fn by_path() {
        assert_sorted(
            &["c.ex:1", "a.ex:1", "b.ex:1"],
            &["a.ex:1", "b.ex:1", "c.ex:1"],
        );
    }

    #[test]
    fn path_before_lines() {
        assert_sorted(&["b.ex:1", "a.ex:99"], &["a.ex:99", "b.ex:1"]);
    }

    #[test]
    fn start_lines_are_compared_as_numbers() {
        assert_sorted(
            &["a.ex:10", "a.ex:9", "a.ex:100", "a.ex:2"],
            &["a.ex:2", "a.ex:9", "a.ex:10", "a.ex:100"],
        );
    }

    #[test]
    fn end_lines_break_ties_as_numbers() {
        assert_sorted(
            &["a.ex:3-10", "a.ex:3-4", "a.ex:3", "a.ex:3-9"],
            &["a.ex:3", "a.ex:3-4", "a.ex:3-9", "a.ex:3-10"],
        );
    }

    #[test]
    fn start_line_before_end_line() {
        assert_sorted(&["a.ex:5-6", "a.ex:2-90"], &["a.ex:2-90", "a.ex:5-6"]);
    }

    #[test]
    fn paths_are_compared_as_written() {
        assert_sorted(
            &["a.ex:1", "./a.ex:1", "../a.ex:1", "/a.ex:1"],
            &["../a.ex:1", "./a.ex:1", "/a.ex:1", "a.ex:1"],
        );
    }

    #[test]
    fn paths_are_compared_character_by_character() {
        assert_sorted(
            &["a/b.ex:1", "a.ex:1", "a:1", "a-b.ex:1", "ab.ex:1"],
            &["a:1", "a-b.ex:1", "a.ex:1", "a/b.ex:1", "ab.ex:1"],
        );
    }

    #[test]
    fn uppercase_sorts_before_lowercase() {
        assert_sorted(
            &["b.ex:1", "B.ex:1", "a.ex:1", "A.ex:1"],
            &["A.ex:1", "B.ex:1", "a.ex:1", "b.ex:1"],
        );
    }

    #[test]
    fn digits_in_paths_are_compared_as_text() {
        assert_sorted(
            &["f10.ex:1", "f9.ex:1", "f1.ex:1"],
            &["f1.ex:1", "f10.ex:1", "f9.ex:1"],
        );
    }

    #[test]
    fn non_ascii_paths_sort_after_ascii() {
        assert_sorted(
            &["é.ex:1", "z.ex:1", "日本.ex:1", "a.ex:1"],
            &["a.ex:1", "z.ex:1", "é.ex:1", "日本.ex:1"],
        );
    }

    #[test]
    fn quotes_are_ignored() {
        assert_eq!(
            written_body(
                "b.ex:1 a1b2c3d4e5f6 r\n\"a b.ex\":1 a1b2c3d4e5f6 r\na.ex:1 a1b2c3d4e5f6 r\n\"a#b.ex\":1 a1b2c3d4e5f6 r\n"
            ),
            "\n\"a b.ex\"\n:1         a1b2c3d4e5f6 r\n\n\"a#b.ex\"\n:1         a1b2c3d4e5f6 r\n\na.ex\n:1         a1b2c3d4e5f6 r\n\nb.ex\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn escapes_are_compared_as_the_characters_they_stand_for() {
        assert_eq!(
            written_body(
                "\"a\\\\b\":1 a1b2c3d4e5f6 r\n\"a\\tb\":1 a1b2c3d4e5f6 r\n\"a b\":1 a1b2c3d4e5f6 r\n"
            ),
            "\n\"a\\tb\"\n:1         a1b2c3d4e5f6 r\n\n\"a b\"\n:1         a1b2c3d4e5f6 r\n\n\"a\\\\b\"\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn entries_with_the_same_path_and_lines_keep_their_order() {
        assert_eq!(
            written_body(
                "a.ex:1 ffffffffffff zzz\nb.ex:1 a1b2c3d4e5f6 r\na.ex:1 000000000000 aaa\na.ex:1 888888888888 mmm\n"
            ),
            "\na.ex\n:1         ffffffffffff zzz\n:1         000000000000 aaa\n:1         888888888888 mmm\n\nb.ex\n:1         a1b2c3d4e5f6 r\n"
        );
    }

    #[test]
    fn comments_move_with_their_entry() {
        assert_eq!(
            written_body(
                "# about c\n# more about c\nc.ex:1 a1b2c3d4e5f6 r\nb.ex:1 a1b2c3d4e5f6 r\n# about a\na.ex:1 a1b2c3d4e5f6 r\n# end\n"
            ),
            "\na.ex\n# about a\n:1         a1b2c3d4e5f6 r\n\nb.ex\n:1         a1b2c3d4e5f6 r\n\nc.ex\n# about c\n# more about c\n:1         a1b2c3d4e5f6 r\n\n# end\n"
        );
    }

    #[test]
    fn trailing_comments_stay_at_the_end() {
        assert_eq!(
            written_body("b.ex:1 a1b2c3d4e5f6 r\na.ex:1 a1b2c3d4e5f6 r\n# end\n"),
            "\na.ex\n:1         a1b2c3d4e5f6 r\n\nb.ex\n:1         a1b2c3d4e5f6 r\n\n# end\n"
        );
    }

    #[test]
    fn many_entries() {
        let refs: Vec<String> = (1..=300)
            .rev()
            .map(|i| format!("f{}.ex:{}", i % 7, i))
            .collect();
        let input: Vec<&str> = refs.iter().map(|r| r.as_str()).collect();
        let mut expected: Vec<(u32, u32)> = (1..=300).map(|i| (i % 7, i)).collect();
        expected.sort();
        let expected: Vec<String> = expected
            .iter()
            .map(|(f, i)| format!("f{f}.ex:{i}"))
            .collect();
        assert_eq!(written_refs(&body_of(&input)), expected);
    }
}

mod round_trip {
    use super::*;

    const BODIES: &[&str] = &[
        "",
        "a.ex:1 a1b2c3d4e5f6 r\n",
        "# only a comment\n",
        "b.ex:1 a1b2c3d4e5f6 r\na.ex:9 a1b2c3d4e5f6 r\na.ex:10 a1b2c3d4e5f6 r\n",
        "# c\n\n# d\nz.ex:1-9 a1b2c3d4e5f6 some   reason\n\"my file.ex\":3 a1b2c3d4e5f6 See #12\n# end  \n",
        "  \"a.ex\":+1   a1b2c3d4e5f6\tr  \r\n\r\n#x\r\na.ex:1 a1b2c3d4e5f6 dup\r\n",
        "# one\nb.ex\n# two\n:7 a1b2c3d4e5f6 r\n# three\n:2-3 a1b2c3d4e5f6 r\n\"b c.ex\" :1 a1b2c3d4e5f6 r\n:12345-12399 a1b2c3d4e5f6 r\nb.ex:1 a1b2c3d4e5f6 r\n# end\n",
        "./a.ex\n:1 a1b2c3d4e5f6 r\na.ex\n:1 a1b2c3d4e5f6 r\n+++\n:1 a1b2c3d4e5f6 r\n",
    ];

    #[test]
    fn written_document_parses_back_to_the_same_content() {
        for body in BODIES {
            let document = parse(body);
            let reparsed = parse_text(&format_document(&document));
            assert_eq!(reparsed.frontmatter, document.frontmatter, "body {body:?}");
            assert_eq!(
                reparsed.trailing_comments, document.trailing_comments,
                "body {body:?}"
            );
            assert_eq!(
                reparsed.entries.len(),
                document.entries.len(),
                "body {body:?}"
            );
            let reparsed_entries = unlined(&reparsed);
            for entry in unlined(&document) {
                assert!(
                    reparsed_entries.contains(&entry),
                    "body {body:?} lost {entry:?}"
                );
            }
        }
    }

    #[test]
    fn writing_a_written_document_changes_nothing() {
        for body in BODIES {
            let once = written(body);
            let twice = format_document(&parse_text(&once));
            assert_eq!(twice, once, "body {body:?}");
        }
    }

    #[test]
    fn normalized_file_is_written_unchanged() {
        let text = "+++\nversion = 2\nformat = \"lcov\"\n+++\n\na.ex\n# why\n:1         a1b2c3d4e5f6 r\n:2-3       a1b2c3d4e5f6 r\n\n# about 7\n:7         a1b2c3d4e5f6 r\n\nb.ex\n# about b\n:1         a1b2c3d4e5f6 r\n\n# end\n";
        assert_eq!(format_document(&parse_text(text)), text);
    }
}

mod entry_lines {
    use super::*;

    #[test]
    fn first_entry_follows_the_frontmatter() {
        assert_eq!(entry_lines("a.ex:1 a1b2c3d4e5f6 r\n"), [Some(4)]);
    }

    #[test]
    fn entries_are_numbered_by_their_line_in_the_file() {
        assert_eq!(
            entry_lines("a.ex:1 a1b2c3d4e5f6 r\nb.ex:1 a1b2c3d4e5f6 r\nc.ex:1 a1b2c3d4e5f6 r\n"),
            [Some(4), Some(5), Some(6)]
        );
    }

    #[test]
    fn blank_and_comment_lines_are_counted() {
        assert_eq!(
            entry_lines(
                "\n# why\n# more\na.ex:1 a1b2c3d4e5f6 r\n\n\nb.ex:1 a1b2c3d4e5f6 r\n# end\n"
            ),
            [Some(7), Some(10)]
        );
    }

    #[test]
    fn line_of_an_entry_is_its_own_line_not_the_line_of_its_comments() {
        assert_eq!(
            entry_lines("# one\n# two\na.ex:1 a1b2c3d4e5f6 r\n"),
            [Some(6)]
        );
    }

    #[test]
    fn lines_of_a_longer_frontmatter_are_counted() {
        let document = parse_text(
            "+++\nversion = 2\nformat = \"lcov\"\n# note\n\nreport = \"lcov.info\"\n+++\na.ex:1 a1b2c3d4e5f6 r\n",
        );
        assert_eq!(document.entries[0].line, Some(8));
    }

    #[test]
    fn crlf_lines_are_counted_once() {
        let document = parse_text(
            "+++\r\nversion = 2\r\n+++\r\n\r\na.ex:1 a1b2c3d4e5f6 r\r\nb.ex:1 a1b2c3d4e5f6 r\r\n",
        );
        assert_eq!(
            document.entries.iter().map(|e| e.line).collect::<Vec<_>>(),
            [Some(5), Some(6)]
        );
    }

    #[test]
    fn leading_bom_does_not_shift_the_lines() {
        let document = parse_text("\u{feff}+++\nversion = 2\n+++\na.ex:1 a1b2c3d4e5f6 r\n");
        assert_eq!(document.entries[0].line, Some(4));
    }

    #[test]
    fn last_entry_without_newline() {
        assert_eq!(
            entry_lines("a.ex:1 a1b2c3d4e5f6 r\nb.ex:1 a1b2c3d4e5f6 r"),
            [Some(4), Some(5)]
        );
    }

    #[test]
    fn entries_keep_their_line_when_the_file_is_not_sorted() {
        assert_eq!(
            entry_lines("z.ex:9 a1b2c3d4e5f6 r\na.ex:1 a1b2c3d4e5f6 r\n"),
            [Some(4), Some(5)]
        );
    }

    #[test]
    fn line_numbers_are_not_written() {
        let document = parse("b.ex:1 a1b2c3d4e5f6 r\na.ex:1 a1b2c3d4e5f6 r\n");
        let written = format_document(&document);
        assert_eq!(
            written,
            "+++\nversion = 2\n+++\n\na.ex\n:1         a1b2c3d4e5f6 r\n\nb.ex\n:1         a1b2c3d4e5f6 r\n"
        );
    }
}
