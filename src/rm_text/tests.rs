use super::*;
use crate::check::{EntryRef, OtherEntry};
use crate::exit_codes::Status;
use crate::rm::{CommentsMovedTo, RangeNotFound, RemovedEntry};

fn entry(line: u32, range: &str, reason: &str) -> EntryRef {
    EntryRef {
        line,
        range: range.to_string(),
        path: "unused/in/text.ex".to_string(),
        start: 1,
        end: 1,
        hash: "a1b2c3d4e5f6".to_string(),
        reason: reason.to_string(),
    }
}

fn removed(line: u32, range: &str, reason: &str) -> RemovedEntry {
    RemovedEntry {
        entry: entry(line, range, reason),
        comments: vec![],
        comments_moved_to: None,
    }
}

fn with_comments(
    line: u32,
    range: &str,
    reason: &str,
    comments: &[&str],
    moved_to: CommentsMovedTo,
) -> RemovedEntry {
    RemovedEntry {
        entry: entry(line, range, reason),
        comments: comments.iter().map(|comment| comment.to_string()).collect(),
        comments_moved_to: Some(moved_to),
    }
}

fn moved_to(range: &str) -> CommentsMovedTo {
    CommentsMovedTo::Entry {
        range: range.to_string(),
        path: "unused/in/text.ex".to_string(),
        start: 1,
        end: 1,
    }
}

fn not_found(range: &str) -> RangeNotFound {
    RangeNotFound::NotFound {
        range: range.to_string(),
        path: "unused/in/text.ex".to_string(),
        start: 1,
        end: 1,
    }
}

fn overlap(range: &str, entries: &[(u32, &str)]) -> RangeNotFound {
    RangeNotFound::Overlap {
        range: range.to_string(),
        path: "unused/in/text.ex".to_string(),
        start: 1,
        end: 1,
        entries: entries
            .iter()
            .map(|(line, range)| OtherEntry {
                line: *line,
                range: range.to_string(),
            })
            .collect(),
    }
}

fn response(removed: Vec<RemovedEntry>, skipped: Vec<RangeNotFound>) -> RmResponse {
    RmResponse {
        status: Status::Ok,
        excuse_file: "test-excuses.txt".to_string(),
        removed,
        skipped,
    }
}

#[test]
fn example_of_the_spec() {
    assert_eq!(
        render_rm(&response(
            vec![with_comments(
                6,
                "lib/a.ex:2-3",
                "Debug helper",
                &["# Legacy parser helpers"],
                moved_to("lib/b.ex:4")
            )],
            vec![
                not_found("lib/b.ex:7"),
                overlap("lib/a.ex:2", &[(6, "lib/a.ex:2-3")]),
            ]
        )),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         removed: 1\n\
         \x20 - entry: lib/a.ex:2-3\n\
         \x20   line: 6\n\
         \x20   reason: Debug helper\n\
         \x20   comments: moved above lib/b.ex:4, to review\n\
         \x20     # Legacy parser helpers\n\
         skipped: 2\n\
         \x20 - kind: not_found\n\
         \x20   range: lib/b.ex:7\n\
         \x20 - kind: overlap\n\
         \x20   range: lib/a.ex:2\n\
         \x20   entries: lib/a.ex:2-3 at line 6\n"
    );
}

#[test]
fn removed_entries_without_comments_and_nothing_skipped() {
    assert_eq!(
        render_rm(&response(
            vec![
                removed(12, "lib/b.ex:4", "Unreachable"),
                removed(6, "lib/a.ex:1", "Debug helper"),
            ],
            vec![]
        )),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         removed: 2\n\
         \x20 - entry: lib/b.ex:4\n\
         \x20   line: 12\n\
         \x20   reason: Unreachable\n\
         \x20 - entry: lib/a.ex:1\n\
         \x20   line: 6\n\
         \x20   reason: Debug helper\n\
         skipped: 0\n"
    );
}

#[test]
fn nothing_removed() {
    assert_eq!(
        render_rm(&response(vec![], vec![not_found("lib/z.ex:1")])),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         removed: 0\n\
         skipped: 1\n\
         \x20 - kind: not_found\n\
         \x20   range: lib/z.ex:1\n"
    );
}

#[test]
fn comments_moved_to_the_end_of_the_file() {
    assert_eq!(
        render_rm(&response(
            vec![with_comments(
                9,
                "lib/c.ex:1",
                "r",
                &["# first", "#", "# third  "],
                CommentsMovedTo::EndOfFile
            )],
            vec![]
        )),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         removed: 1\n\
         \x20 - entry: lib/c.ex:1\n\
         \x20   line: 9\n\
         \x20   reason: r\n\
         \x20   comments: moved to the end of the file, to review\n\
         \x20     # first\n\
         \x20     #\n\
         \x20     # third  \n\
         skipped: 0\n"
    );
}

#[test]
fn overlap_of_several_entries() {
    let text = render_rm(&response(
        vec![],
        vec![overlap(
            "lib/a.ex:2-5",
            &[(6, "lib/a.ex:2-3"), (7, "lib/a.ex:5"), (12, "lib/a.ex:1-9")],
        )],
    ));
    assert!(
        text.ends_with(
            "  - kind: overlap\n    range: lib/a.ex:2-5\n    entries: lib/a.ex:2-3 at line 6, lib/a.ex:5 at line 7, lib/a.ex:1-9 at line 12\n"
        ),
        "{text}"
    );
}

#[test]
fn every_item_is_printed() {
    let removed: Vec<RemovedEntry> = (1..=150)
        .map(|line| removed(line, &format!("lib/a.ex:{line}"), "r"))
        .collect();
    let skipped: Vec<RangeNotFound> = (1..=150)
        .map(|line| not_found(&format!("lib/b.ex:{line}")))
        .collect();
    let text = render_rm(&response(removed, skipped));
    assert_eq!(text.lines().count(), 4 + 3 * 150 + 2 * 150);
    assert!(text.contains("removed: 150\n"), "{text}");
    assert!(text.contains("skipped: 150\n"), "{text}");
    assert!(
        text.ends_with("  - kind: not_found\n    range: lib/b.ex:150\n"),
        "{text}"
    );
    assert!(!text.contains("other problem"), "{text}");
}

#[test]
fn ranges_reasons_and_comments_are_printed_as_they_are() {
    assert_eq!(
        render_rm(&RmResponse {
            status: Status::Ok,
            excuse_file: "../mes excuses été.txt".to_string(),
            removed: vec![with_comments(
                6,
                "\"lib/my file.ex\":3",
                "uses # and \"quotes\": ok",
                &["# été \\ \"x\""],
                moved_to("\"../doc/c#.ex\":2-4")
            )],
            skipped: vec![overlap("\"a b.ex\":1", &[(7, "\"a b.ex\":1-2")])],
        }),
        "status: ok\n\
         excuse_file: ../mes excuses été.txt\n\
         removed: 1\n\
         \x20 - entry: \"lib/my file.ex\":3\n\
         \x20   line: 6\n\
         \x20   reason: uses # and \"quotes\": ok\n\
         \x20   comments: moved above \"../doc/c#.ex\":2-4, to review\n\
         \x20     # été \\ \"x\"\n\
         skipped: 1\n\
         \x20 - kind: overlap\n\
         \x20   range: \"a b.ex\":1\n\
         \x20   entries: \"a b.ex\":1-2 at line 7\n"
    );
}

#[test]
fn hashes_and_separate_range_fields_are_left_out() {
    let text = render_rm(&response(
        vec![with_comments(
            6,
            "lib/a.ex:1",
            "r",
            &["# c"],
            moved_to("lib/b.ex:1"),
        )],
        vec![not_found("lib/z.ex:1")],
    ));
    assert!(!text.contains("a1b2c3d4e5f6"), "{text}");
    assert!(!text.contains("unused/in/text.ex"), "{text}");
}

#[test]
fn text_ends_with_a_single_newline() {
    for response in [
        response(vec![removed(6, "lib/a.ex:1", "r")], vec![]),
        response(vec![], vec![not_found("lib/a.ex:1")]),
    ] {
        let text = render_rm(&response);
        assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
    }
}
