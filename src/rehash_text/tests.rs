use super::*;
use crate::check::{EntryRef, OtherEntry};
use crate::exit_codes::Status;
use crate::rehash::RehashedEntry;

fn rehashed(line: u32, range: &str, reason: &str) -> RehashedEntry {
    RehashedEntry {
        entry: EntryRef {
            line,
            range: range.to_string(),
            path: "unused/in/text.ex".to_string(),
            start: 1,
            end: 1,
            hash: "4dc1c286ea52".to_string(),
            reason: reason.to_string(),
        },
        previous_hash: "c60f8ba575c1".to_string(),
    }
}

fn unchanged(line: u32, range: &str) -> OtherEntry {
    OtherEntry {
        line,
        range: range.to_string(),
    }
}

fn response(rehashed: Vec<RehashedEntry>, unchanged: Vec<OtherEntry>) -> RehashResponse {
    RehashResponse {
        status: Status::Ok,
        excuse_file: "test-excuses.txt".to_string(),
        rehashed,
        unchanged,
    }
}

#[test]
fn response_from_the_spec() {
    assert_eq!(
        render_rehash(&response(
            vec![rehashed(6, "lib/a.ex:2-3", "Debug helper")],
            vec![unchanged(7, "lib/a.ex:5")],
        )),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         rehashed: 1\n\
         \x20 - entry: lib/a.ex:2-3\n\
         \x20   line: 6\n\
         \x20   reason: Debug helper\n\
         unchanged: 1\n"
    );
}

#[test]
fn nothing_rehashed() {
    assert_eq!(
        render_rehash(&response(vec![], vec![])),
        "status: ok\nexcuse_file: test-excuses.txt\nrehashed: 0\nunchanged: 0\n"
    );
}

#[test]
fn unchanged_entries_are_only_counted() {
    let unchanged: Vec<OtherEntry> = (1..=3000)
        .map(|line| unchanged(line, &format!("lib/a.ex:{line}")))
        .collect();
    assert_eq!(
        render_rehash(&response(vec![], unchanged)),
        "status: ok\nexcuse_file: test-excuses.txt\nrehashed: 0\nunchanged: 3000\n"
    );
}

#[test]
fn every_rehashed_entry_is_printed_in_order() {
    let entries: Vec<RehashedEntry> = (1..=500)
        .rev()
        .map(|line| rehashed(line + 5, &format!("lib/a.ex:{line}"), "r"))
        .collect();
    let text = render_rehash(&response(entries, vec![unchanged(1, "lib/b.ex:1")]));
    assert_eq!(text.lines().count(), 3 + 500 * 3 + 1);
    assert!(
        text.starts_with(
            "status: ok\nexcuse_file: test-excuses.txt\nrehashed: 500\n  - entry: lib/a.ex:500\n    line: 505\n"
        ),
        "{text}"
    );
    assert!(
        text.ends_with("  - entry: lib/a.ex:1\n    line: 6\n    reason: r\nunchanged: 1\n"),
        "{text}"
    );
}

#[test]
fn reasons_and_ranges_are_printed_as_they_are() {
    assert_eq!(
        render_rehash(&response(
            vec![
                rehashed(
                    6,
                    "\"lib/my file.ex\":1-4",
                    "Uses `x` and \"quotes\" \\ ünïcode # #"
                ),
                rehashed(7, "../other/a.ex:3", "Sibling"),
            ],
            vec![],
        )),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         rehashed: 2\n\
         \x20 - entry: \"lib/my file.ex\":1-4\n\
         \x20   line: 6\n\
         \x20   reason: Uses `x` and \"quotes\" \\ ünïcode # #\n\
         \x20 - entry: ../other/a.ex:3\n\
         \x20   line: 7\n\
         \x20   reason: Sibling\n\
         unchanged: 0\n"
    );
}

#[test]
fn excuse_file_in_a_parent_directory() {
    let response = RehashResponse {
        excuse_file: "../../test-excuses.txt".to_string(),
        ..response(vec![], vec![unchanged(6, "a.ex:1")])
    };
    assert_eq!(
        render_rehash(&response),
        "status: ok\nexcuse_file: ../../test-excuses.txt\nrehashed: 0\nunchanged: 1\n"
    );
}
