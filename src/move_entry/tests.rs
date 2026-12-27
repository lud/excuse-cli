use super::*;
use crate::entry_checks::EntryCheckError;
use crate::excuse_hasher;
use crate::test_support::{Locked, TestDir};
use serde_json::{Value, json};
use std::fs;

// The frontmatter of the test projects takes the first five lines of the excuse
// file, so its first body line is line 6. The report it configures does not
// exist: `move` never reads it.
const FRONTMATTER: &str =
    "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

// A hash that matches no code of the test projects.
const GONE: &str = "000000000000";

fn h(block: &str) -> String {
    let lines = excuse_hasher::from_bytes(block.as_bytes());
    lines
        .hash_range((1, lines.line_count()))
        .expect("hashing a whole block")
}

fn project(body: &str) -> TestDir {
    let tmp = TestDir::new();
    tmp.dir("proj/lib");
    tmp.file("proj/test-excuses.txt", format!("{FRONTMATTER}{body}"));
    tmp
}

fn options(cwd: &str, from: &str, to: &str) -> MoveOptions {
    MoveOptions {
        cwd: cwd.to_string(),
        exfile: None,
        from: from.to_string(),
        to: to.to_string(),
    }
}

fn run_with(options: &MoveOptions) -> (Result<MoveResponse, Error>, Vec<Warning>) {
    let mut warnings = Vec::new();
    let result = move_entry(options, &mut |warning| warnings.push(warning));
    (result, warnings)
}

fn run(tmp: &TestDir, from: &str, to: &str) -> MoveResponse {
    match run_with(&options(&tmp.path("proj"), from, to)).0 {
        Ok(response) => response,
        Err(err) => panic!("move failed: {err:?}"),
    }
}

fn error(tmp: &TestDir, from: &str, to: &str) -> Error {
    match run_with(&options(&tmp.path("proj"), from, to)).0 {
        Err(err) => err,
        Ok(response) => panic!("expected an error, got {response:?}"),
    }
}

// The problems of a refusal, as the error encodes them.
fn refused(tmp: &TestDir, from: &str, to: &str) -> Value {
    let error = error(tmp, from, to);
    assert_eq!(error.code(), "move_refused");
    let encoded = serde_json::to_value(&error).expect("encoding the error");
    assert_eq!(
        encoded["details"]["path"],
        json!(tmp.path("proj/test-excuses.txt"))
    );
    encoded["details"]["problems"].clone()
}

fn invalid_arguments(tmp: &TestDir, from: &str, to: &str) -> String {
    match error(tmp, from, to) {
        Error::InvalidArguments { message } => message,
        other => panic!("expected invalid arguments, got {other:?}"),
    }
}

fn excuses(tmp: &TestDir) -> String {
    fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading the excuse file")
}

fn range_text(path: &str, (start, end): (u32, u32)) -> String {
    if start == end {
        format!("{path}:{start}")
    } else {
        format!("{path}:{start}-{end}")
    }
}

fn entry(line: u32, path: &str, lines: (u32, u32), hash: &str, reason: &str) -> EntryRef {
    EntryRef {
        line,
        range: range_text(path, lines),
        path: path.to_string(),
        start: lines.0,
        end: lines.1,
        hash: hash.to_string(),
        reason: reason.to_string(),
    }
}

fn moved(entry: EntryRef, previous_range: &str, previous_hash: &str) -> MovedEntry {
    MovedEntry {
        entry,
        previous_range: previous_range.to_string(),
        previous_hash: previous_hash.to_string(),
    }
}

// A problem with the fields every kind has, then those of its kind.
fn problem(kind: &str, path: &str, lines: (u32, u32), fields: Value) -> Value {
    let mut problem = json!({
        "kind": kind,
        "range": range_text(path, lines),
        "path": path,
        "start": lines.0,
        "end": lines.1,
    });
    let object = problem.as_object_mut().expect("an object");
    object.extend(fields.as_object().expect("an object").clone());
    problem
}

mod an_entry_at_from_and_to_free {
    use super::*;

    #[test]
    fn the_same_code_at_to() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} Debug helper\n"));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\n");
        assert_eq!(
            run(&tmp, "lib/a.ex:1-2", "lib/a.ex:3-4"),
            MoveResponse {
                status: Status::Ok,
                excuse_file: "test-excuses.txt".to_string(),
                moved: vec![moved(
                    entry(6, "lib/a.ex", (3, 4), &ab, "Debug helper"),
                    "lib/a.ex:1-2",
                    &ab
                )],
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:3-4       {ab} Debug helper\n")
        );
    }

    #[test]
    fn other_code_at_to_of_another_number_of_lines() {
        let ab = h("a\nb");
        let cde = h("c\nd\ne");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} Debug helper\n"));
        tmp.file("proj/lib/a.ex", "x\ny\nc\nd\ne\n");
        assert_eq!(
            run(&tmp, "lib/a.ex:1-2", "lib/a.ex:3-5").moved,
            vec![moved(
                entry(6, "lib/a.ex", (3, 5), &cde, "Debug helper"),
                "lib/a.ex:1-2",
                &ab
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:3-5       {cde} Debug helper\n")
        );
    }

    #[test]
    fn to_in_the_same_file_keeps_the_path_as_written() {
        let a = h("a");
        let tmp = project(&format!("./lib/a.ex:1 {a} r\n"));
        tmp.file("proj/lib/a.ex", "x\na\n");
        assert_eq!(
            run(&tmp, "lib/a.ex:1", "lib/a.ex:2").moved,
            vec![moved(
                entry(6, "lib/a.ex", (2, 2), &a, "r"),
                "lib/a.ex:1",
                &a
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\n./lib/a.ex\n:2         {a} r\n")
        );
    }

    #[test]
    fn to_in_another_file_is_written_relative_to_the_directory_of_the_excuse_file() {
        let a = h("a");
        let tmp = project(&format!("lib/a.ex:1 {a} r\n"));
        tmp.file("proj/lib/a.ex", "x\n");
        tmp.file("proj/lib/helpers.ex", "y\na\n");
        // Given as an absolute path, so the path written is not the one given.
        let to = tmp.path("proj/lib/helpers.ex:2");
        assert_eq!(
            run(&tmp, "lib/a.ex:1", &to).moved,
            vec![moved(
                entry(6, "lib/helpers.ex", (2, 2), &a, "r"),
                "lib/a.ex:1",
                &a
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/helpers.ex\n:2         {a} r\n")
        );
    }

    #[test]
    fn both_ranges_given_from_a_subdirectory() {
        let a = h("a");
        let tmp = project(&format!("lib/a.ex:1 {a} r\n"));
        tmp.file("proj/lib/a.ex", "x\n");
        tmp.file("proj/lib/sub/b.ex", "y\na\n");
        let options = options(&tmp.path("proj/lib"), "a.ex:1", "sub/b.ex:2");
        assert_eq!(
            run_with(&options).0.expect("the entry moves"),
            MoveResponse {
                status: Status::Ok,
                excuse_file: "../test-excuses.txt".to_string(),
                moved: vec![moved(entry(6, "sub/b.ex", (2, 2), &a, "r"), "a.ex:1", &a)],
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/sub/b.ex\n:2         {a} r\n")
        );
    }

    #[test]
    fn an_entry_with_comments_that_moves_past_another_entry() {
        let ab = h("a\nb");
        let c = h("c");
        let tmp = project(&format!(
            "# about ab\nlib/a.ex:1-2 {ab} ab\nlib/a.ex:3 {c} c\n"
        ));
        tmp.file("proj/lib/a.ex", "x\ny\nc\na\nb\n");
        assert_eq!(
            run(&tmp, "lib/a.ex:1-2", "lib/a.ex:4-5").moved,
            vec![moved(
                entry(7, "lib/a.ex", (4, 5), &ab, "ab"),
                "lib/a.ex:1-2",
                &ab
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:3         {c} c\n\n# about ab\n:4-5       {ab} ab\n"
            )
        );
    }

    #[test]
    fn to_overlapping_the_old_range_of_the_entry_itself() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:2-3 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\n");
        assert_eq!(
            run(&tmp, "lib/a.ex:2-3", "lib/a.ex:3-4").moved,
            vec![moved(
                entry(6, "lib/a.ex", (3, 4), &ab, "r"),
                "lib/a.ex:2-3",
                &ab
            )]
        );
    }

    #[test]
    fn the_source_file_of_from_no_longer_exists() {
        let a = h("a");
        let tmp = project(&format!("lib/gone.ex:4 {a} r\n"));
        tmp.file("proj/lib/a.ex", "a\n");
        assert_eq!(
            run(&tmp, "lib/gone.ex:4", "lib/a.ex:1").moved,
            vec![moved(
                entry(6, "lib/a.ex", (1, 1), &a, "r"),
                "lib/gone.ex:4",
                &a
            )]
        );
    }

    #[test]
    fn from_outside_the_directory_of_the_excuse_file() {
        let a = h("a");
        let tmp = project(&format!("../other/a.ex:3 {a} r\n"));
        tmp.file("proj/lib/a.ex", "a\n");
        assert_eq!(
            run(&tmp, "../other/a.ex:3", "lib/a.ex:1").moved,
            vec![moved(
                entry(6, "lib/a.ex", (1, 1), &a, "r"),
                "../other/a.ex:3",
                &a
            )]
        );
    }

    #[test]
    fn the_configured_coverage_report_is_not_a_valid_report() {
        let a = h("a");
        let tmp = project(&format!("lib/a.ex:1 {a} r\n"));
        tmp.file("proj/lib/a.ex", "x\na\n");
        tmp.file("proj/cover/lcov.info", "not a report\n");
        assert_eq!(
            run(&tmp, "lib/a.ex:1", "lib/a.ex:2").moved,
            vec![moved(
                entry(6, "lib/a.ex", (2, 2), &a, "r"),
                "lib/a.ex:1",
                &a
            )]
        );
    }
}

#[test]
fn duplicate_entries_at_from_all_move_in_file_order() {
    let a = h("a");
    let z = h("z");
    let tmp = project(&format!(
        "lib/a.ex:1 {GONE} first\nlib/a.ex:3 {z} other\n./lib/a.ex:1-1 {a} second\n"
    ));
    tmp.file("proj/lib/a.ex", "x\na\nz\n");
    assert_eq!(
        run(&tmp, "lib/a.ex:1", "lib/a.ex:2").moved,
        vec![
            moved(
                entry(6, "lib/a.ex", (2, 2), &a, "first"),
                "lib/a.ex:1",
                GONE
            ),
            moved(entry(8, "lib/a.ex", (2, 2), &a, "second"), "lib/a.ex:1", &a),
        ]
    );
    assert_eq!(
        excuses(&tmp),
        format!(
            "{FRONTMATTER}\n./lib/a.ex\n:2         {a} second\n\nlib/a.ex\n:2         {a} first\n:3         {z} other\n"
        )
    );
}

mod from_matches_no_entry {
    use super::*;

    #[test]
    fn no_entry_shares_a_line_with_it() {
        let a = h("a");
        let body = format!("lib/a.ex:1 {a} before\nlib/b.ex:2 {a} other file\n");
        let tmp = project(&body);
        tmp.file("proj/lib/a.ex", "a\nx\ny\n");
        assert_eq!(
            refused(&tmp, "lib/a.ex:2", "lib/a.ex:3"),
            json!([problem(
                "not_found",
                &tmp.path("proj/lib/a.ex"),
                (2, 2),
                json!({"entries": []})
            )])
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn entries_share_lines_with_it() {
        let tmp = project(&format!(
            "lib/a.ex:4-5 {GONE} second\nlib/a.ex:2-3 {GONE} first\nlib/a.ex:6 {GONE} after\n"
        ));
        tmp.file("proj/lib/a.ex", "1\n2\n3\n4\n5\n6\n7\n");
        let source = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&tmp, "lib/a.ex:3-4", "lib/a.ex:7"),
            json!([problem(
                "not_found",
                &source,
                (3, 4),
                json!({"entries": [
                    {"line": 6, "range": format!("{source}:4-5")},
                    {"line": 7, "range": format!("{source}:2-3")},
                ]})
            )])
        );
    }

    #[test]
    fn to_overlaps_an_entry_too() {
        let a = h("a");
        let tmp = project(&format!("lib/a.ex:1 {a} r\n"));
        tmp.file("proj/lib/a.ex", "a\nx\n");
        assert_eq!(
            refused(&tmp, "lib/a.ex:2", "lib/a.ex:1"),
            json!([problem(
                "not_found",
                &tmp.path("proj/lib/a.ex"),
                (2, 2),
                json!({"entries": []})
            )])
        );
    }

    #[test]
    fn to_has_a_problem_of_its_own() {
        let a = h("a");
        let tmp = project(&format!("lib/a.ex:1 {a} r\n"));
        tmp.file("proj/lib/a.ex", "a\nx\n");
        assert_eq!(
            refused(&tmp, "lib/a.ex:2", "lib/nope.ex:1"),
            json!([
                problem(
                    "not_found",
                    &tmp.path("proj/lib/a.ex"),
                    (2, 2),
                    json!({"entries": []})
                ),
                problem(
                    "missing_file",
                    &tmp.path("proj/lib/nope.ex"),
                    (1, 1),
                    json!({})
                ),
            ])
        );
    }
}

mod to_is_refused {
    use super::*;

    // An entry at `lib/a.ex:1`, in a file of two lines.
    fn movable() -> (TestDir, String) {
        let body = format!("lib/a.ex:1 {} r\n", h("a"));
        let tmp = project(&body);
        tmp.file("proj/lib/a.ex", "a\nx\n");
        (tmp, format!("{FRONTMATTER}{body}"))
    }

    #[test]
    fn outside_the_directory_of_the_excuse_file() {
        let (tmp, before) = movable();
        let outside = tmp.file("other/b.ex", "a\n");
        assert_eq!(
            refused(&tmp, "lib/a.ex:1", "../other/b.ex:1"),
            json!([problem("outside_root", &outside, (1, 1), json!({}))])
        );
        assert_eq!(excuses(&tmp), before);
    }

    #[test]
    fn a_directory() {
        let (tmp, before) = movable();
        let directory = tmp.dir("proj/lib/sub");
        assert_eq!(
            refused(&tmp, "lib/a.ex:1", "lib/sub:1"),
            json!([problem("not_a_file", &directory, (1, 1), json!({}))])
        );
        assert_eq!(excuses(&tmp), before);
    }

    #[test]
    fn a_file_that_does_not_exist() {
        let (tmp, before) = movable();
        assert_eq!(
            refused(&tmp, "lib/a.ex:1", "lib/nope.ex:1"),
            json!([problem(
                "missing_file",
                &tmp.path("proj/lib/nope.ex"),
                (1, 1),
                json!({})
            )])
        );
        assert_eq!(excuses(&tmp), before);
    }

    #[test]
    fn past_the_end_of_its_file() {
        let (tmp, before) = movable();
        assert_eq!(
            refused(&tmp, "lib/a.ex:1", "lib/a.ex:2-3"),
            json!([problem(
                "past_end_of_file",
                &tmp.path("proj/lib/a.ex"),
                (2, 3),
                json!({"file_lines": 2})
            )])
        );
        assert_eq!(excuses(&tmp), before);
    }

    #[test]
    fn only_blank_lines() {
        let (tmp, before) = movable();
        let blank = tmp.file("proj/lib/blank.ex", "x\n\n \t\n");
        assert_eq!(
            refused(&tmp, "lib/a.ex:1", "lib/blank.ex:2-3"),
            json!([problem("blank", &blank, (2, 3), json!({}))])
        );
        assert_eq!(excuses(&tmp), before);
    }

    #[test]
    fn sharing_lines_with_two_entries_that_do_not_move() {
        let a = h("a");
        let c = h("c");
        let body = format!(
            "lib/a.ex:5-6 {GONE} stale\nlib/a.ex:1 {a} moves\nlib/a.ex:3 {c} sound\nlib/a.ex:7 {GONE} after\n"
        );
        let tmp = project(&body);
        tmp.file("proj/lib/a.ex", "a\nb\nc\nd\ne\nf\ng\n");
        let source = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&tmp, "lib/a.ex:1", "lib/a.ex:3-5"),
            json!([
                problem(
                    "overlap",
                    &source,
                    (3, 5),
                    json!({"other": {"line": 6, "range": format!("{source}:5-6")}})
                ),
                problem(
                    "overlap",
                    &source,
                    (3, 5),
                    json!({"other": {"line": 8, "range": format!("{source}:3")}})
                ),
            ])
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }
}

#[test]
fn both_ranges_invalid() {
    let tmp = project("");
    assert_eq!(
        invalid_arguments(&tmp, "lib/a.ex:0", "lib/a.ex:5-2"),
        "invalid range `lib/a.ex:0`: invalid line number"
    );
}

#[test]
fn only_to_invalid() {
    let tmp = project("");
    assert_eq!(
        invalid_arguments(&tmp, "lib/a.ex:1", "lib/a.ex:5-2"),
        "invalid range `lib/a.ex:5-2`: the end is before the start"
    );
}

#[test]
fn the_source_file_of_to_cannot_be_read() {
    let a = h("a");
    let body = format!("lib/a.ex:1 {a} r\n");
    let tmp = project(&body);
    tmp.file("proj/lib/a.ex", "a\n");
    let source = tmp.file("proj/lib/b.ex", "a\n");
    let locked = Locked::new(&source);
    match error(&tmp, "lib/a.ex:1", "lib/b.ex:1") {
        Error::Source(EntryCheckError::Unreadable { path, .. }) => assert_eq!(path, source),
        other => panic!("expected an unreadable source, got {other:?}"),
    }
    drop(locked);
    assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
}

#[test]
fn the_excuse_file_cannot_be_written() {
    let a = h("a");
    let body = format!("lib/a.ex:1 {a} r\n");
    let tmp = project(&body);
    tmp.file("proj/lib/a.ex", "x\na\n");
    let path = tmp.path("proj/test-excuses.txt");
    let locked = Locked::read_only(&path);
    match error(&tmp, "lib/a.ex:1", "lib/a.ex:2") {
        Error::ExcuseFileUnwritable { path: reported, .. } => assert_eq!(reported, path),
        other => panic!("expected an unwritable excuse file, got {other:?}"),
    }
    drop(locked);
    assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
}

#[test]
fn an_unknown_frontmatter_key() {
    let a = h("a");
    let tmp = project("");
    tmp.file("proj/lib/a.ex", "x\na\n");
    tmp.file(
        "proj/test-excuses.txt",
        format!("+++\nversion = 2\ncolour = true\n+++\nlib/a.ex:1 {a} r\n"),
    );
    let (result, warnings) = run_with(&options(&tmp.path("proj"), "lib/a.ex:1", "lib/a.ex:2"));
    assert_eq!(
        result.expect("the entry moves").moved,
        vec![moved(
            entry(5, "lib/a.ex", (2, 2), &a, "r"),
            "lib/a.ex:1",
            &a
        )]
    );
    assert_eq!(
        warnings,
        vec![Warning::UnknownFrontmatterKey {
            key: "colour".to_string()
        }]
    );
}
