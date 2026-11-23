use super::*;
use crate::add::AddedEntry;
use crate::exit_codes::Status;

fn entry(range: &str, reason: &str) -> AddedEntry {
    AddedEntry {
        range: range.to_string(),
        path: "unused/in/text.ex".to_string(),
        start: 1,
        end: 1,
        hash: "a1b2c3d4e5f6".to_string(),
        reason: reason.to_string(),
    }
}

fn response(excuse_file: &str, added: Vec<AddedEntry>) -> AddResponse {
    AddResponse {
        status: Status::Ok,
        excuse_file: excuse_file.to_string(),
        added,
    }
}

#[test]
fn one_entry() {
    assert_eq!(
        render_add(&response(
            "test-excuses.txt",
            vec![entry("lib/a.ex:3", "Debug helper only used in IEx")]
        )),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         added: 1\n\
         \x20 - range: lib/a.ex:3\n\
         \x20   reason: Debug helper only used in IEx\n"
    );
}

#[test]
fn several_entries_in_the_order_of_the_response() {
    assert_eq!(
        render_add(&response(
            "test-excuses.txt",
            vec![
                entry("lib/b.ex:10-12", "Debug helper"),
                entry("lib/a.ex:3", "Debug helper"),
                entry("lib/a.ex:1", "Debug helper"),
            ]
        )),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         added: 3\n\
         \x20 - range: lib/b.ex:10-12\n\
         \x20   reason: Debug helper\n\
         \x20 - range: lib/a.ex:3\n\
         \x20   reason: Debug helper\n\
         \x20 - range: lib/a.ex:1\n\
         \x20   reason: Debug helper\n"
    );
}

#[test]
fn hash_and_separate_range_fields_are_left_out() {
    let text = render_add(&response(
        "test-excuses.txt",
        vec![entry("lib/a.ex:3", "a reason")],
    ));
    assert!(!text.contains("a1b2c3d4e5f6"), "{text}");
    assert!(!text.contains("unused/in/text.ex"), "{text}");
}

#[test]
fn every_entry_is_printed() {
    let added: Vec<AddedEntry> = (1..=300)
        .map(|line| entry(&format!("lib/a.ex:{line}"), "a reason"))
        .collect();
    let text = render_add(&response("test-excuses.txt", added));
    assert!(text.contains("added: 300\n"), "{text}");
    assert_eq!(text.lines().count(), 3 + 2 * 300);
    assert!(
        text.ends_with("  - range: lib/a.ex:300\n    reason: a reason\n"),
        "{text}"
    );
    assert!(!text.contains("other"), "{text}");
}

#[test]
fn excuse_file_in_a_parent_directory() {
    let text = render_add(&response(
        "../../test-excuses.txt",
        vec![entry("a.ex:3", "a reason")],
    ));
    assert!(
        text.starts_with("status: ok\nexcuse_file: ../../test-excuses.txt\nadded: 1\n"),
        "{text}"
    );
}

#[test]
fn ranges_and_reasons_are_printed_as_they_are() {
    assert_eq!(
        render_add(&response(
            "mes excuses été.txt",
            vec![
                entry("\"lib/my file.ex\":3", "uses # and \"quotes\": ok"),
                entry("../other/a.ex:4-5", "été — unicode \\ backslash"),
            ]
        )),
        "status: ok\n\
         excuse_file: mes excuses été.txt\n\
         added: 2\n\
         \x20 - range: \"lib/my file.ex\":3\n\
         \x20   reason: uses # and \"quotes\": ok\n\
         \x20 - range: ../other/a.ex:4-5\n\
         \x20   reason: été — unicode \\ backslash\n"
    );
}

#[test]
fn text_ends_with_a_single_newline() {
    let text = render_add(&response(
        "test-excuses.txt",
        vec![entry("lib/a.ex:3", "a reason")],
    ));
    assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
}
