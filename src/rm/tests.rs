use super::*;
use crate::paths::{self, DiscoveryError};
use crate::test_support::{Locked, TestDir};
use std::fs;

// Hashes are never checked by `rm`: any valid hash will do.
const H1: &str = "111111111111";
const H2: &str = "222222222222";
const H3: &str = "333333333333";

// The frontmatter of the test projects takes the first five lines of the excuse
// file, so its first body line is line 6. The report it configures does not
// exist: `rm` never reads it.
const FRONTMATTER: &str =
    "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

fn project(body: &str) -> TestDir {
    let tmp = TestDir::new();
    tmp.dir("proj/lib");
    tmp.file("proj/test-excuses.txt", format!("{FRONTMATTER}{body}"));
    tmp
}

fn options(cwd: &str, ranges: &[&str]) -> RmOptions {
    RmOptions {
        cwd: cwd.to_string(),
        exfile: None,
        ranges: ranges.iter().map(|range| range.to_string()).collect(),
        if_exists: false,
    }
}

fn if_exists(cwd: &str, ranges: &[&str]) -> RmOptions {
    RmOptions {
        if_exists: true,
        ..options(cwd, ranges)
    }
}

fn run_with(options: &RmOptions) -> (Result<RmResponse, Error>, Vec<Warning>) {
    let mut warnings = Vec::new();
    let result = rm(options, &mut |warning| warnings.push(warning));
    (result, warnings)
}

fn run(options: &RmOptions) -> RmResponse {
    match run_with(options).0 {
        Ok(response) => response,
        Err(err) => panic!("rm failed: {err:?}"),
    }
}

fn error(options: &RmOptions) -> Error {
    match run_with(options).0 {
        Err(err) => err,
        Ok(response) => panic!("expected an error, got {response:?}"),
    }
}

fn invalid_arguments(options: &RmOptions) -> String {
    match error(options) {
        Error::InvalidArguments { message } => message,
        other => panic!("expected invalid arguments, got {other:?}"),
    }
}

fn refused(options: &RmOptions) -> (String, Vec<RangeNotFound>) {
    match error(options) {
        Error::RmRefused { path, problems } => (path, problems),
        other => panic!("expected a refusal, got {other:?}"),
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

fn removed(entry: EntryRef) -> RemovedEntry {
    RemovedEntry {
        entry,
        comments: Vec::new(),
        comments_moved_to: None,
    }
}

fn with_comments(entry: EntryRef, comments: &[&str], moved_to: CommentsMovedTo) -> RemovedEntry {
    RemovedEntry {
        entry,
        comments: comments.iter().map(|comment| comment.to_string()).collect(),
        comments_moved_to: Some(moved_to),
    }
}

fn moved_to(path: &str, lines: (u32, u32)) -> CommentsMovedTo {
    CommentsMovedTo::Entry {
        range: range_text(path, lines),
        path: path.to_string(),
        start: lines.0,
        end: lines.1,
    }
}

fn not_found(path: &str, lines: (u32, u32)) -> RangeNotFound {
    RangeNotFound::NotFound {
        range: range_text(path, lines),
        path: path.to_string(),
        start: lines.0,
        end: lines.1,
    }
}

fn overlap(path: &str, lines: (u32, u32), entries: &[(u32, &str)]) -> RangeNotFound {
    RangeNotFound::Overlap {
        range: range_text(path, lines),
        path: path.to_string(),
        start: lines.0,
        end: lines.1,
        entries: entries
            .iter()
            .map(|(line, range)| OtherEntry {
                line: *line,
                range: range.to_string(),
            })
            .collect(),
    }
}

mod removing {
    use super::*;

    #[test]
    fn one_entry() {
        let tmp = project(&format!(
            "lib/a.ex:2-3 {H1} Debug helper\nlib/b.ex:4 {H2} Unreachable\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:2-3"]));
        assert_eq!(
            response,
            RmResponse {
                status: Status::Ok,
                excuse_file: "test-excuses.txt".to_string(),
                removed: vec![removed(entry(6, "lib/a.ex", (2, 3), H1, "Debug helper"))],
                skipped: vec![],
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/b.ex\n:4         {H2} Unreachable\n")
        );
    }

    #[test]
    fn last_entry_leaves_the_frontmatter_alone() {
        let tmp = project(&format!("\nlib/a.ex:3 {H1} r\n"));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:3"]));
        assert_eq!(
            response.removed,
            vec![removed(entry(7, "lib/a.ex", (3, 3), H1, "r"))]
        );
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn single_line_written_either_way() {
        let tmp = project(&format!("lib/a.ex:12-12 {H1} r\nlib/b.ex:5 {H2} r\n"));
        let response = run(&options(
            &tmp.path("proj"),
            &["lib/a.ex:12", "lib/b.ex:5-5"],
        ));
        assert_eq!(
            response.removed,
            vec![
                removed(entry(6, "lib/a.ex", (12, 12), H1, "r")),
                removed(entry(7, "lib/b.ex", (5, 5), H2, "r")),
            ]
        );
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn several_ranges_in_the_order_of_the_arguments() {
        let tmp = project(&format!(
            "lib/a.ex:1 {H1} first\nlib/b.ex:1 {H2} second\nlib/c.ex:1 {H3} third\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/c.ex:1", "lib/a.ex:1"]));
        assert_eq!(
            response.removed,
            vec![
                removed(entry(8, "lib/c.ex", (1, 1), H3, "third")),
                removed(entry(6, "lib/a.ex", (1, 1), H1, "first")),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/b.ex\n:1         {H2} second\n")
        );
    }

    #[test]
    fn paths_are_compared_once_resolved() {
        let tmp = project(&format!(
            "./lib/a.ex:3 {H1} dot\nlib/../lib/b.ex:4 {H2} dot dot\nlib//c.ex:5 {H3} slashes\n"
        ));
        let response = run(&options(
            &tmp.path("proj"),
            &["lib/a.ex:3", "./lib/b.ex:4", "\"lib/c.ex\":5"],
        ));
        assert_eq!(
            response.removed,
            vec![
                removed(entry(6, "lib/a.ex", (3, 3), H1, "dot")),
                removed(entry(7, "lib/b.ex", (4, 4), H2, "dot dot")),
                removed(entry(8, "lib/c.ex", (5, 5), H3, "slashes")),
            ]
        );
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn absolute_argument() {
        let tmp = project(&format!("lib/a.ex:3 {H1} r\n"));
        let absolute = tmp.path("proj/lib/a.ex:3");
        let response = run(&options(&tmp.path("proj"), &[absolute.as_str()]));
        assert_eq!(
            response.removed,
            vec![removed(entry(6, "lib/a.ex", (3, 3), H1, "r"))]
        );
    }

    #[test]
    fn from_a_subdirectory() {
        let tmp = project(&format!("lib/a.ex:3 {H1} r\nlib/b.ex:3 {H2} r\n"));
        let response = run(&options(&tmp.path("proj/lib"), &["a.ex:3"]));
        assert_eq!(
            response,
            RmResponse {
                status: Status::Ok,
                excuse_file: "../test-excuses.txt".to_string(),
                removed: vec![removed(entry(6, "a.ex", (3, 3), H1, "r"))],
                skipped: vec![],
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/b.ex\n:3         {H2} r\n")
        );
    }

    #[test]
    fn quoted_paths_and_special_characters() {
        let tmp = project(&format!(
            "\"lib/my file.ex\":3 {H1} space\n\"lib/c#.ex\":4 {H2} hash\nlib/été.ex:5 {H3} unicode\n"
        ));
        let response = run(&options(
            &tmp.path("proj"),
            &["lib/my file.ex:3", "\"lib/c#.ex\":4", "lib/été.ex:5"],
        ));
        assert_eq!(
            response.removed,
            vec![
                RemovedEntry {
                    entry: EntryRef {
                        line: 6,
                        range: "\"lib/my file.ex\":3".to_string(),
                        path: "lib/my file.ex".to_string(),
                        start: 3,
                        end: 3,
                        hash: H1.to_string(),
                        reason: "space".to_string(),
                    },
                    comments: vec![],
                    comments_moved_to: None,
                },
                RemovedEntry {
                    entry: EntryRef {
                        line: 7,
                        range: "\"lib/c#.ex\":4".to_string(),
                        path: "lib/c#.ex".to_string(),
                        start: 4,
                        end: 4,
                        hash: H2.to_string(),
                        reason: "hash".to_string(),
                    },
                    comments: vec![],
                    comments_moved_to: None,
                },
                removed(entry(8, "lib/été.ex", (5, 5), H3, "unicode")),
            ]
        );
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn stale_entries_and_entries_of_missing_files() {
        let tmp = project(&format!(
            "lib/gone.ex:3 {H1} missing file\nlib/a.ex:1-2 {H2} stale\nlib/a.ex:900 {H3} past the end\n"
        ));
        tmp.file("proj/lib/a.ex", "x\ny\n");
        let response = run(&options(
            &tmp.path("proj"),
            &["lib/gone.ex:3", "lib/a.ex:1-2", "lib/a.ex:900"],
        ));
        assert_eq!(response.removed.len(), 3);
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn source_files_are_never_read() {
        let tmp = project(&format!("lib/secret.ex:3 {H1} r\n"));
        let source = tmp.file("proj/lib/secret.ex", "a\nb\nc\n");
        let _locked = Locked::new(&source);
        let response = run(&options(&tmp.path("proj"), &["lib/secret.ex:3"]));
        assert_eq!(response.removed.len(), 1);
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn no_coverage_report_is_needed() {
        let tmp = TestDir::new();
        tmp.file(
            "proj/test-excuses.txt",
            format!("+++\nversion = 2\n+++\nlib/a.ex:3 {H1} r\n"),
        );
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:3"]));
        assert_eq!(
            response.removed,
            vec![removed(entry(4, "lib/a.ex", (3, 3), H1, "r"))]
        );
        assert_eq!(
            fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading"),
            "+++\nversion = 2\n+++\n"
        );
    }

    #[test]
    fn entry_outside_the_directory_of_the_excuse_file() {
        let tmp = project(&format!(
            "../other/a.ex:3 {H1} outside\n/elsewhere/b.ex:4 {H2} absolute\nlib/a.ex:1 {H3} kept\n"
        ));
        let response = run(&options(
            &tmp.path("proj"),
            &["../other/a.ex:3", "/elsewhere/b.ex:4"],
        ));
        let elsewhere = paths::relative(&tmp.path("proj"), "/elsewhere/b.ex");
        assert_eq!(
            response.removed,
            vec![
                removed(entry(6, "../other/a.ex", (3, 3), H1, "outside")),
                removed(entry(7, &elsewhere, (4, 4), H2, "absolute")),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:1         {H3} kept\n")
        );
    }

    #[test]
    fn identical_entries_are_all_removed_in_file_order() {
        let tmp = project(&format!(
            "lib/a.ex:3 {H1} first\nlib/b.ex:1 {H3} kept\n./lib/a.ex:3-3 {H2} second\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:3"]));
        assert_eq!(
            response.removed,
            vec![
                removed(entry(6, "lib/a.ex", (3, 3), H1, "first")),
                removed(entry(8, "lib/a.ex", (3, 3), H2, "second")),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/b.ex\n:1         {H3} kept\n")
        );
    }

    #[test]
    fn duplicate_arguments_count_once() {
        let tmp = project(&format!("lib/a.ex:3 {H1} r\nlib/b.ex:4 {H2} r\n"));
        let response = run(&options(
            &tmp.path("proj"),
            &["lib/b.ex:4", "lib/a.ex:3", "./lib/a.ex:3-3", "lib/b.ex:4"],
        ));
        assert_eq!(
            response.removed,
            vec![
                removed(entry(7, "lib/b.ex", (4, 4), H2, "r")),
                removed(entry(6, "lib/a.ex", (3, 3), H1, "r")),
            ]
        );
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn only_the_exact_entry_among_overlapping_ones() {
        let tmp = project(&format!(
            "lib/a.ex:1-5 {H1} wide\nlib/a.ex:3-8 {H2} overlapping\nlib/a.ex:3 {H3} inside\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:3-8"]));
        assert_eq!(
            response.removed,
            vec![removed(entry(7, "lib/a.ex", (3, 8), H2, "overlapping"))]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:1-5       {H1} wide\n:3         {H3} inside\n")
        );
    }

    #[test]
    fn the_file_is_written_sorted_and_normalized() {
        let tmp = project(&format!(
            "lib/c.ex:1 {H1} c\r\n\r\n   lib/a.ex:+02-03\t{H2}   a  \nlib/b.ex:1 {H3} b\nlib/z.ex:1 {H1} z\n"
        ));
        run(&options(&tmp.path("proj"), &["lib/z.ex:1"]));
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:2-3       {H2} a\n\nlib/b.ex\n:1         {H3} b\n\nlib/c.ex\n:1         {H1} c\n"
            )
        );
    }

    #[test]
    fn exfile_option() {
        let tmp = project(&format!("lib/a.ex:3 {H1} r\n"));
        tmp.file(
            "proj/config/custom.txt",
            format!("{FRONTMATTER}../lib/a.ex:3 {H2} custom\n"),
        );
        let response = run(&RmOptions {
            exfile: Some("config/custom.txt".to_string()),
            ..options(&tmp.path("proj"), &["lib/a.ex:3"])
        });
        assert_eq!(
            response,
            RmResponse {
                status: Status::Ok,
                excuse_file: "config/custom.txt".to_string(),
                removed: vec![removed(entry(6, "lib/a.ex", (3, 3), H2, "custom"))],
                skipped: vec![],
            }
        );
        assert_eq!(
            fs::read_to_string(tmp.path("proj/config/custom.txt")).expect("reading"),
            FRONTMATTER
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}lib/a.ex:3 {H1} r\n"));
    }
}

mod grouped_entries {
    use super::*;

    #[test]
    fn entry_holding_the_path_leaves_it_to_the_others() {
        for body in [
            format!("lib/a.ex\n:1 {H1} one\n:2 {H2} two\n:3 {H3} three\nlib/b.ex\n:1 {H1} b\n"),
            format!("lib/a.ex:1 {H1} one\n:2 {H2} two\n:3 {H3} three\nlib/b.ex:1 {H1} b\n"),
        ] {
            let tmp = project(&body);
            run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
            assert_eq!(
                excuses(&tmp),
                format!(
                    "{FRONTMATTER}\nlib/a.ex\n:2         {H2} two\n:3         {H3} three\n\nlib/b.ex\n:1         {H1} b\n"
                ),
                "body {body:?}"
            );
        }
    }

    #[test]
    fn last_entry_of_a_path_removes_the_path() {
        let tmp = project(&format!(
            "\nlib/a.ex\n:1         {H1} a\n\nlib/b.ex\n:1         {H2} b\n"
        ));
        run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/b.ex\n:1         {H2} b\n")
        );
    }

    #[test]
    fn line_of_a_removed_entry_is_the_line_of_its_colon() {
        let tmp = project(&format!(
            "\nlib/a.ex\n# why\n:1         {H1} one\n:2         {H2} two\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1", "lib/a.ex:2"]));
        assert_eq!(
            response.removed,
            vec![
                with_comments(
                    entry(9, "lib/a.ex", (1, 1), H1, "one"),
                    &["# why"],
                    CommentsMovedTo::EndOfFile
                ),
                removed(entry(10, "lib/a.ex", (2, 2), H2, "two")),
            ]
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}\n# why\n"));
    }

    #[test]
    fn comments_move_inside_the_group() {
        let tmp = project(&format!(
            "\nlib/a.ex\n# about the file\n:1         {H1} one\n:2         {H2} two\n"
        ));
        run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n# about the file\n:2         {H2} two\n")
        );
    }

    #[test]
    fn version_1_file_becomes_version_2() {
        let tmp = project("");
        let version_1 = FRONTMATTER.replace("version = 2", "version = 1");
        tmp.file(
            "proj/test-excuses.txt",
            format!("{version_1}\nlib/a.ex:1 {H1} one\nlib/a.ex:2 {H2} two\n"),
        );
        run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {H2} two\n")
        );
    }

    #[test]
    fn version_1_file_is_left_untouched_when_nothing_is_removed() {
        let tmp = project("");
        let version_1 = FRONTMATTER.replace("version = 2", "version = 1");
        let text = format!("{version_1}\nlib/a.ex:1 {H1} one\n");
        tmp.file("proj/test-excuses.txt", &text);
        run(&if_exists(&tmp.path("proj"), &["lib/a.ex:9"]));
        assert_eq!(excuses(&tmp), text);
    }
}

mod not_found {
    use super::*;

    #[test]
    fn refusal_lists_every_range_in_the_order_of_the_arguments() {
        let body = format!("lib/a.ex:2-3 {H1} r\nlib/b.ex:1 {H2} r\n");
        let tmp = project(&body);
        let root = tmp.path("proj");
        let (path, problems) = refused(&options(
            &root,
            &["lib/b.ex:7", "lib/a.ex:2-3", "lib/a.ex:2", "lib/b.ex:1"],
        ));
        assert_eq!(path, format!("{root}/test-excuses.txt"));
        assert_eq!(
            problems,
            vec![
                not_found(&format!("{root}/lib/b.ex"), (7, 7)),
                overlap(
                    &format!("{root}/lib/a.ex"),
                    (2, 2),
                    &[(6, &format!("{root}/lib/a.ex:2-3"))]
                ),
            ]
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn refusal_message() {
        let tmp = project(&format!("lib/a.ex:2-3 {H1} r\n"));
        let root = tmp.path("proj");
        assert_eq!(
            error(&options(&root, &["lib/b.ex:7"])).to_string(),
            format!(
                "cannot remove from the excuse file {root}/test-excuses.txt: the request has 1 problem"
            )
        );
        assert_eq!(
            error(&options(&root, &["lib/b.ex:7", "lib/a.ex:3"])).to_string(),
            format!(
                "cannot remove from the excuse file {root}/test-excuses.txt: the request has 2 problems"
            )
        );
    }

    #[test]
    fn overlaps_of_a_range() {
        let tmp = project(&format!(
            "lib/a.ex:5 {H1} r\nlib/a.ex:1-2 {H2} r\nlib/a.ex:3 {H3} r\nlib/b.ex:2-5 {H1} r\n"
        ));
        let root = tmp.path("proj");
        let a = format!("{root}/lib/a.ex");
        let (_, problems) = refused(&options(
            &root,
            &["lib/a.ex:2-5", "lib/a.ex:1-10", "lib/a.ex:4", "lib/a.ex:6"],
        ));
        assert_eq!(
            problems,
            vec![
                overlap(
                    &a,
                    (2, 5),
                    &[
                        (6, &format!("{a}:5")),
                        (7, &format!("{a}:1-2")),
                        (8, &format!("{a}:3")),
                    ]
                ),
                overlap(
                    &a,
                    (1, 10),
                    &[
                        (6, &format!("{a}:5")),
                        (7, &format!("{a}:1-2")),
                        (8, &format!("{a}:3")),
                    ]
                ),
                not_found(&a, (4, 4)),
                not_found(&a, (6, 6)),
            ]
        );
    }

    #[test]
    fn range_inside_an_entry() {
        let tmp = project(&format!("lib/a.ex:2-8 {H1} r\n"));
        let root = tmp.path("proj");
        let a = format!("{root}/lib/a.ex");
        let (_, problems) = refused(&options(
            &root,
            &["lib/a.ex:2", "lib/a.ex:8", "lib/a.ex:3-7"],
        ));
        assert_eq!(
            problems,
            vec![
                overlap(&a, (2, 2), &[(6, &format!("{a}:2-8"))]),
                overlap(&a, (8, 8), &[(6, &format!("{a}:2-8"))]),
                overlap(&a, (3, 7), &[(6, &format!("{a}:2-8"))]),
            ]
        );
    }

    #[test]
    fn adjacent_ranges_and_other_files_do_not_overlap() {
        let tmp = project(&format!("lib/a.ex:2-3 {H1} r\n"));
        let root = tmp.path("proj");
        let (_, problems) = refused(&options(
            &root,
            &[
                "lib/a.ex:1",
                "lib/a.ex:4",
                "lib/b.ex:2-3",
                "lib:2",
                "lib/a.ex/:2",
            ],
        ));
        assert_eq!(
            problems,
            vec![
                not_found(&format!("{root}/lib/a.ex"), (1, 1)),
                not_found(&format!("{root}/lib/a.ex"), (4, 4)),
                not_found(&format!("{root}/lib/b.ex"), (2, 3)),
                not_found(&format!("{root}/lib"), (2, 2)),
                not_found(&format!("{root}/lib/a.ex/"), (2, 2)),
            ]
        );
    }

    #[test]
    fn overlap_names_entries_by_their_resolved_path() {
        let tmp = project(&format!("./lib/x/../a.ex:2-3 {H1} r\n"));
        let root = tmp.path("proj");
        let (_, problems) = refused(&options(&root, &["lib/a.ex:3"]));
        assert_eq!(
            problems,
            vec![overlap(
                &format!("{root}/lib/a.ex"),
                (3, 3),
                &[(6, &format!("{root}/lib/a.ex:2-3"))]
            )]
        );
    }

    #[test]
    fn overlap_with_an_entry_removed_by_the_same_request() {
        let tmp = project(&format!("lib/a.ex:2-3 {H1} r\n"));
        let root = tmp.path("proj");
        let (_, problems) = refused(&options(&root, &["lib/a.ex:2-3", "lib/a.ex:3"]));
        assert_eq!(
            problems,
            vec![overlap(
                &format!("{root}/lib/a.ex"),
                (3, 3),
                &[(6, &format!("{root}/lib/a.ex:2-3"))]
            )]
        );
    }

    #[test]
    fn range_outside_the_directory_of_the_excuse_file() {
        let tmp = project(&format!("lib/a.ex:3 {H1} r\n"));
        let root = tmp.path("proj");
        let (_, problems) = refused(&options(&root, &["../other/a.ex:3"]));
        assert_eq!(problems, vec![not_found(&tmp.path("other/a.ex"), (3, 3))]);
    }

    #[test]
    fn quoted_path_in_a_problem() {
        let tmp = project(&format!("\"lib/my file.ex\":2-3 {H1} r\n"));
        let root = tmp.path("proj");
        let (_, problems) = refused(&options(&root, &["lib/my file.ex:3", "lib/my file.ex:9"]));
        let path = format!("{root}/lib/my file.ex");
        assert_eq!(
            problems,
            vec![
                RangeNotFound::Overlap {
                    range: format!("\"{path}\":3"),
                    path: path.clone(),
                    start: 3,
                    end: 3,
                    entries: vec![OtherEntry {
                        line: 6,
                        range: format!("\"{path}\":2-3"),
                    }],
                },
                RangeNotFound::NotFound {
                    range: format!("\"{path}\":9"),
                    path: path.clone(),
                    start: 9,
                    end: 9,
                },
            ]
        );
    }

    #[test]
    fn duplicate_arguments_are_reported_once() {
        let tmp = project(&format!("lib/a.ex:3 {H1} r\n"));
        let root = tmp.path("proj");
        let (_, problems) = refused(&options(&root, &["lib/b.ex:7", "./lib/b.ex:7-7"]));
        assert_eq!(
            problems,
            vec![not_found(&format!("{root}/lib/b.ex"), (7, 7))]
        );
    }

    #[test]
    fn empty_excuse_file() {
        let tmp = project("");
        let root = tmp.path("proj");
        let (_, problems) = refused(&options(&root, &["lib/a.ex:3"]));
        assert_eq!(
            problems,
            vec![not_found(&format!("{root}/lib/a.ex"), (3, 3))]
        );
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }
}

mod if_exists {
    use super::*;

    #[test]
    fn ranges_not_found_are_skipped() {
        let tmp = project(&format!("lib/a.ex:2-3 {H1} r\nlib/b.ex:1 {H2} kept\n"));
        let response = run(&if_exists(
            &tmp.path("proj"),
            &["lib/c.ex:7", "lib/a.ex:2-3", "lib/a.ex:2", "./lib/c.ex:7"],
        ));
        assert_eq!(
            response,
            RmResponse {
                status: Status::Ok,
                excuse_file: "test-excuses.txt".to_string(),
                removed: vec![removed(entry(6, "lib/a.ex", (2, 3), H1, "r"))],
                skipped: vec![
                    not_found("lib/c.ex", (7, 7)),
                    overlap("lib/a.ex", (2, 2), &[(6, "lib/a.ex:2-3")]),
                ],
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/b.ex\n:1         {H2} kept\n")
        );
    }

    #[test]
    fn skipped_paths_are_relative_to_the_current_directory() {
        let tmp = project(&format!("lib/a.ex:2-3 {H1} r\n"));
        let response = run(&if_exists(
            &tmp.path("proj/lib"),
            &["a.ex:3", "../../other/b.ex:1"],
        ));
        assert_eq!(
            response.skipped,
            vec![
                overlap("a.ex", (3, 3), &[(6, "a.ex:2-3")]),
                not_found("../../other/b.ex", (1, 1)),
            ]
        );
    }

    #[test]
    fn nothing_removed_leaves_the_file_untouched() {
        let body = format!("lib/c.ex:1   {H1}   unsorted\r\n\n# comment\nlib/a.ex:1 {H2} r\n");
        let tmp = project(&body);
        let response = run(&if_exists(
            &tmp.path("proj"),
            &["lib/z.ex:1", "lib/a.ex:1-2"],
        ));
        assert_eq!(response.removed, vec![]);
        assert_eq!(response.skipped.len(), 2);
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn nothing_removed_from_a_read_only_file() {
        let tmp = project(&format!("lib/a.ex:1 {H1} r\n"));
        let _locked = Locked::read_only(&tmp.path("proj/test-excuses.txt"));
        let response = run(&if_exists(&tmp.path("proj"), &["lib/z.ex:1"]));
        assert_eq!(response.removed, vec![]);
        assert_eq!(response.skipped, vec![not_found("lib/z.ex", (1, 1))]);
    }

    #[test]
    fn every_range_found() {
        let tmp = project(&format!("lib/a.ex:1 {H1} r\n"));
        let response = run(&if_exists(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(response.removed.len(), 1);
        assert_eq!(response.skipped, vec![]);
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }
}

mod comments {
    use super::*;

    #[test]
    fn comments_move_to_the_next_entry() {
        let tmp = project(&format!(
            "# about a\nlib/a.ex:1 {H1} a\nlib/b.ex:1 {H2} b\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            response.removed,
            vec![with_comments(
                entry(7, "lib/a.ex", (1, 1), H1, "a"),
                &["# about a"],
                moved_to("lib/b.ex", (1, 1))
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/b.ex\n# about a\n:1         {H2} b\n")
        );
    }

    #[test]
    fn comments_merge_with_those_of_the_next_entry() {
        let tmp = project(&format!(
            "# section\n\n# about a\nlib/a.ex:1 {H1} a\n\n# about b\nlib/b.ex:1 {H2} b\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            response.removed,
            vec![with_comments(
                entry(9, "lib/a.ex", (1, 1), H1, "a"),
                &["# section", "# about a"],
                moved_to("lib/b.ex", (1, 1))
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/b.ex\n# section\n# about a\n# about b\n:1         {H2} b\n"
            )
        );
    }

    #[test]
    fn comments_of_the_last_entry_move_to_the_end_of_the_file() {
        let tmp = project(&format!(
            "lib/a.ex:1 {H1} a\n# about b\nlib/b.ex:1 {H2} b\n# trailing\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/b.ex:1"]));
        assert_eq!(
            response.removed,
            vec![with_comments(
                entry(8, "lib/b.ex", (1, 1), H2, "b"),
                &["# about b"],
                CommentsMovedTo::EndOfFile
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:1         {H1} a\n\n# about b\n# trailing\n")
        );
    }

    #[test]
    fn comments_of_the_only_entry() {
        let tmp = project(&format!("# about a\nlib/a.ex:1 {H1} a\n"));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            response.removed[0].comments_moved_to,
            Some(CommentsMovedTo::EndOfFile)
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}\n# about a\n"));
    }

    #[test]
    fn next_entry_in_the_file_not_in_sorted_order() {
        let tmp = project(&format!(
            "# about b\nlib/b.ex:1 {H1} b\nlib/a.ex:1 {H2} a\nlib/c.ex:1 {H3} c\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/b.ex:1"]));
        assert_eq!(
            response.removed[0].comments_moved_to,
            Some(moved_to("lib/a.ex", (1, 1)))
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n# about b\n:1         {H2} a\n\nlib/c.ex\n:1         {H3} c\n"
            )
        );
    }

    #[test]
    fn last_entry_of_an_unsorted_file_moves_its_comments_to_the_end() {
        let tmp = project(&format!(
            "lib/c.ex:1 {H3} c\n# about a\nlib/a.ex:1 {H1} a\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            response.removed[0].comments_moved_to,
            Some(CommentsMovedTo::EndOfFile)
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/c.ex\n:1         {H3} c\n\n# about a\n")
        );
    }

    #[test]
    fn consecutive_removed_entries_pass_their_comments_on() {
        for ranges in [["lib/a.ex:1", "lib/b.ex:1"], ["lib/b.ex:1", "lib/a.ex:1"]] {
            let tmp = project(&format!(
                "# one\nlib/a.ex:1 {H1} a\n# two\nlib/b.ex:1 {H2} b\n# three\nlib/c.ex:1 {H3} c\n"
            ));
            let response = run(&options(&tmp.path("proj"), &ranges));
            for removed in &response.removed {
                assert_eq!(
                    removed.comments_moved_to,
                    Some(moved_to("lib/c.ex", (1, 1))),
                    "ranges {ranges:?}"
                );
            }
            assert_eq!(
                excuses(&tmp),
                format!("{FRONTMATTER}\nlib/c.ex\n# one\n# two\n# three\n:1         {H3} c\n"),
                "ranges {ranges:?}"
            );
        }
    }

    #[test]
    fn consecutive_removed_entries_at_the_end_of_the_file() {
        let tmp = project(&format!(
            "lib/a.ex:1 {H1} a\n# two\nlib/b.ex:1 {H2} b\n# three\nlib/c.ex:1 {H3} c\n# end\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/c.ex:1", "lib/b.ex:1"]));
        assert_eq!(
            response.removed,
            vec![
                with_comments(
                    entry(10, "lib/c.ex", (1, 1), H3, "c"),
                    &["# three"],
                    CommentsMovedTo::EndOfFile
                ),
                with_comments(
                    entry(8, "lib/b.ex", (1, 1), H2, "b"),
                    &["# two"],
                    CommentsMovedTo::EndOfFile
                ),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:1         {H1} a\n\n# two\n# three\n# end\n")
        );
    }

    #[test]
    fn removed_entry_without_comments_passes_on_nothing() {
        let tmp = project(&format!(
            "lib/a.ex:1 {H1} a\n# about b\nlib/b.ex:1 {H2} b\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            response.removed,
            vec![removed(entry(6, "lib/a.ex", (1, 1), H1, "a"))]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/b.ex\n# about b\n:1         {H2} b\n")
        );
    }

    #[test]
    fn identical_entries_with_comments() {
        let tmp = project(&format!(
            "# first\nlib/a.ex:3 {H1} r\n# second\nlib/a.ex:3 {H2} r\nlib/b.ex:1 {H3} b\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:3"]));
        assert_eq!(
            response.removed,
            vec![
                with_comments(
                    entry(7, "lib/a.ex", (3, 3), H1, "r"),
                    &["# first"],
                    moved_to("lib/b.ex", (1, 1))
                ),
                with_comments(
                    entry(9, "lib/a.ex", (3, 3), H2, "r"),
                    &["# second"],
                    moved_to("lib/b.ex", (1, 1))
                ),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/b.ex\n# first\n# second\n:1         {H3} b\n")
        );
    }

    #[test]
    fn comments_are_given_as_written() {
        let tmp = project(&format!(
            "   # indented  \n\t#\n#é \"quoted\" # again\nlib/a.ex:1 {H1} a\nlib/b.ex:1 {H2} b\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            response.removed[0].comments,
            vec!["# indented  ", "#", "#é \"quoted\" # again"]
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/b.ex\n# indented  \n#\n#é \"quoted\" # again\n:1         {H2} b\n"
            )
        );
    }

    #[test]
    fn comments_of_kept_entries_stay() {
        let tmp = project(&format!(
            "# about a\nlib/a.ex:1 {H1} a\n# about b\nlib/b.ex:1 {H2} b\nlib/c.ex:1 {H3} c\n"
        ));
        run(&options(&tmp.path("proj"), &["lib/c.ex:1"]));
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n# about a\n:1         {H1} a\n\nlib/b.ex\n# about b\n:1         {H2} b\n"
            )
        );
    }

    #[test]
    fn moved_to_paths_are_relative_to_the_current_directory() {
        let tmp = project(&format!(
            "# about a\nlib/a.ex:1 {H1} a\n\"doc/my file.ex\":2-4 {H2} b\n"
        ));
        let response = run(&options(&tmp.path("proj/lib"), &["a.ex:1"]));
        assert_eq!(
            response.removed[0].comments_moved_to,
            Some(CommentsMovedTo::Entry {
                range: "\"../doc/my file.ex\":2-4".to_string(),
                path: "../doc/my file.ex".to_string(),
                start: 2,
                end: 4,
            })
        );
    }

    #[test]
    fn skipped_ranges_move_no_comment() {
        let body = format!("# about a\nlib/a.ex:1-2 {H1} a\nlib/b.ex:1 {H2} b\n");
        let tmp = project(&body);
        let response = run(&if_exists(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(response.removed, vec![]);
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }
}

mod arguments {
    use super::*;

    #[test]
    fn invalid_range() {
        let tmp = project(&format!("lib/a.ex:1 {H1} r\n"));
        let cwd = tmp.path("proj");
        assert_eq!(
            invalid_arguments(&options(&cwd, &["lib/a.ex:0"])),
            "invalid range `lib/a.ex:0`: invalid line number"
        );
        assert_eq!(
            invalid_arguments(&options(&cwd, &["lib/a.ex:1", "nope", "lib/a.ex:0"])),
            "invalid range `nope`: expected `path:line` or `path:start-end`"
        );
        assert_eq!(
            invalid_arguments(&options(&cwd, &["lib/a.ex:5-2"])),
            "invalid range `lib/a.ex:5-2`: the end is before the start"
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}lib/a.ex:1 {H1} r\n"));
    }

    #[test]
    fn invalid_range_with_if_exists() {
        let tmp = project("");
        assert_eq!(
            invalid_arguments(&if_exists(&tmp.path("proj"), &["lib/a.ex"])),
            "invalid range `lib/a.ex`: expected `path:line` or `path:start-end`"
        );
    }

    #[test]
    fn no_range() {
        let tmp = project("");
        assert_eq!(
            invalid_arguments(&options(&tmp.path("proj"), &[])),
            "at least one range is required"
        );
    }

    #[test]
    fn arguments_are_checked_before_the_excuse_file_is_looked_for() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("empty");
        assert_eq!(
            invalid_arguments(&options(&cwd, &["lib/a.ex:0"])),
            "invalid range `lib/a.ex:0`: invalid line number"
        );
        assert_eq!(
            invalid_arguments(&options(&cwd, &[])),
            "at least one range is required"
        );
    }

    #[test]
    fn unquoted_path_with_spaces_and_colons() {
        let tmp = project(&format!("\"lib/a b:c.ex\":3 {H1} r\n"));
        let response = run(&options(&tmp.path("proj"), &["lib/a b:c.ex:3"]));
        assert_eq!(response.removed.len(), 1);
        assert_eq!(response.removed[0].entry.path, "lib/a b:c.ex");
    }
}

mod errors {
    use super::*;

    #[test]
    fn no_excuse_file() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("empty");
        match error(&options(&cwd, &["lib/a.ex:1"])) {
            Error::Discovery(DiscoveryError::NotFound { start }) => assert_eq!(start, cwd),
            other => panic!("expected the excuse file not found, got {other:?}"),
        }
    }

    #[test]
    fn missing_exfile_option_target() {
        let tmp = project("");
        let err = error(&RmOptions {
            exfile: Some("nope.txt".to_string()),
            ..options(&tmp.path("proj"), &["lib/a.ex:1"])
        });
        assert_eq!(err.code(), "excuse_file_missing");
    }

    #[test]
    fn invalid_excuse_file() {
        let tmp = project("lib/a.ex:1 nothash r\n");
        let err = error(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(err.code(), "excuse_file_invalid");
    }

    #[test]
    fn invalid_arguments_come_before_an_invalid_excuse_file() {
        let tmp = project("lib/a.ex:1 nothash r\n");
        let err = error(&options(&tmp.path("proj"), &["lib/a.ex:0"]));
        assert_eq!(err.code(), "invalid_arguments");
    }

    #[test]
    fn refusal_comes_before_the_write() {
        let body = format!("lib/a.ex:1 {H1} r\n");
        let tmp = project(&body);
        let _locked = Locked::read_only(&tmp.path("proj/test-excuses.txt"));
        let err = error(&options(&tmp.path("proj"), &["lib/a.ex:1", "lib/b.ex:1"]));
        assert_eq!(err.code(), "rm_refused");
    }

    #[test]
    fn unwritable_excuse_file() {
        let body = format!("lib/a.ex:1 {H1} r\n");
        let tmp = project(&body);
        let path = tmp.path("proj/test-excuses.txt");
        let locked = Locked::read_only(&path);
        match error(&options(&tmp.path("proj"), &["lib/a.ex:1"])) {
            Error::ExcuseFileUnwritable { path: reported, .. } => assert_eq!(reported, path),
            other => panic!("expected an unwritable excuse file, got {other:?}"),
        }
        drop(locked);
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }
}

mod warnings {
    use super::*;

    fn unknown(key: &str) -> Warning {
        Warning::UnknownFrontmatterKey {
            key: key.to_string(),
        }
    }

    #[test]
    fn unknown_frontmatter_keys() {
        let tmp = TestDir::new();
        tmp.file(
            "proj/test-excuses.txt",
            format!("+++\nversion = 2\ncolour = true\nshape = 1\n+++\nlib/a.ex:1 {H1} r\n"),
        );
        let (result, warnings) = run_with(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(warnings, vec![unknown("colour"), unknown("shape")]);
    }

    #[test]
    fn warnings_come_before_a_refusal() {
        let tmp = TestDir::new();
        tmp.file(
            "proj/test-excuses.txt",
            "+++\nversion = 2\ncolour = true\n+++\n",
        );
        let (result, warnings) = run_with(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert!(matches!(result, Err(Error::RmRefused { .. })), "{result:?}");
        assert_eq!(warnings, vec![unknown("colour")]);
    }

    #[test]
    fn no_warning_without_unknown_keys() {
        let tmp = project(&format!("lib/a.ex:1 {H1} r\n"));
        let (_, warnings) = run_with(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(warnings, vec![]);
    }
}

mod json {
    use super::*;
    use serde_json::{Value, json};

    fn encoded<T: serde::Serialize>(value: &T) -> Value {
        serde_json::to_value(value).expect("encoding")
    }

    fn response() -> RmResponse {
        RmResponse {
            status: Status::Ok,
            excuse_file: "test-excuses.txt".to_string(),
            removed: vec![
                with_comments(
                    entry(6, "lib/a.ex", (2, 3), H1, "Debug helper"),
                    &["# Legacy parser helpers"],
                    moved_to("lib/b.ex", (4, 4)),
                ),
                with_comments(
                    entry(9, "lib/c.ex", (1, 1), H2, "r"),
                    &["# end"],
                    CommentsMovedTo::EndOfFile,
                ),
                removed(entry(10, "lib/d.ex", (5, 6), H3, "r")),
            ],
            skipped: vec![
                not_found("lib/b.ex", (7, 7)),
                overlap(
                    "lib/a.ex",
                    (2, 2),
                    &[(6, "lib/a.ex:2-3"), (8, "lib/a.ex:5")],
                ),
            ],
        }
    }

    #[test]
    fn response_with_comments_and_skipped_ranges() {
        assert_eq!(
            encoded(&response()),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "removed": [
                    {"line": 6, "range": "lib/a.ex:2-3", "path": "lib/a.ex", "start": 2,
                     "end": 3, "hash": H1, "reason": "Debug helper",
                     "comments": ["# Legacy parser helpers"],
                     "comments_moved_to": {"kind": "entry", "range": "lib/b.ex:4",
                                           "path": "lib/b.ex", "start": 4, "end": 4}},
                    {"line": 9, "range": "lib/c.ex:1", "path": "lib/c.ex", "start": 1,
                     "end": 1, "hash": H2, "reason": "r",
                     "comments": ["# end"],
                     "comments_moved_to": {"kind": "end_of_file"}},
                    {"line": 10, "range": "lib/d.ex:5-6", "path": "lib/d.ex", "start": 5,
                     "end": 6, "hash": H3, "reason": "r",
                     "comments": [], "comments_moved_to": null},
                ],
                "skipped": [
                    {"kind": "not_found", "range": "lib/b.ex:7", "path": "lib/b.ex",
                     "start": 7, "end": 7},
                    {"kind": "overlap", "range": "lib/a.ex:2", "path": "lib/a.ex",
                     "start": 2, "end": 2,
                     "entries": [{"line": 6, "range": "lib/a.ex:2-3"},
                                 {"line": 8, "range": "lib/a.ex:5"}]},
                ],
            })
        );
    }

    #[test]
    fn empty_lists_are_written() {
        let response = RmResponse {
            removed: vec![],
            skipped: vec![],
            ..response()
        };
        assert_eq!(
            serde_json::to_string(&response).expect("encoding"),
            "{\"status\":\"ok\",\"excuse_file\":\"test-excuses.txt\",\"removed\":[],\"skipped\":[]}"
        );
    }

    #[test]
    fn keys_are_written_in_a_fixed_order() {
        let response = RmResponse {
            removed: vec![with_comments(
                entry(6, "lib/a.ex", (2, 3), H1, "r"),
                &["# c"],
                moved_to("lib/b.ex", (4, 4)),
            )],
            skipped: vec![overlap("lib/a.ex", (2, 2), &[(6, "lib/a.ex:2-3")])],
            ..response()
        };
        assert_eq!(
            serde_json::to_string(&response).expect("encoding"),
            "{\"status\":\"ok\",\"excuse_file\":\"test-excuses.txt\",\
             \"removed\":[{\"line\":6,\"range\":\"lib/a.ex:2-3\",\"path\":\"lib/a.ex\",\"start\":2,\"end\":3,\
             \"hash\":\"111111111111\",\"reason\":\"r\",\"comments\":[\"# c\"],\
             \"comments_moved_to\":{\"kind\":\"entry\",\"range\":\"lib/b.ex:4\",\"path\":\"lib/b.ex\",\"start\":4,\"end\":4}}],\
             \"skipped\":[{\"kind\":\"overlap\",\"range\":\"lib/a.ex:2\",\"path\":\"lib/a.ex\",\"start\":2,\"end\":2,\
             \"entries\":[{\"line\":6,\"range\":\"lib/a.ex:2-3\"}]}]}"
        );
    }

    #[test]
    fn refusal() {
        let error = Error::RmRefused {
            path: "/proj/test-excuses.txt".to_string(),
            problems: vec![
                not_found("/proj/lib/b.ex", (7, 7)),
                overlap("/proj/lib/a.ex", (2, 2), &[(6, "/proj/lib/a.ex:2-3")]),
            ],
        };
        assert_eq!(
            serde_json::to_string(&error).expect("encoding"),
            "{\"code\":\"rm_refused\",\
             \"message\":\"cannot remove from the excuse file /proj/test-excuses.txt: the request has 2 problems\",\
             \"details\":{\"path\":\"/proj/test-excuses.txt\",\"problems\":[\
             {\"kind\":\"not_found\",\"range\":\"/proj/lib/b.ex:7\",\"path\":\"/proj/lib/b.ex\",\"start\":7,\"end\":7},\
             {\"kind\":\"overlap\",\"range\":\"/proj/lib/a.ex:2\",\"path\":\"/proj/lib/a.ex\",\"start\":2,\"end\":2,\
             \"entries\":[{\"line\":6,\"range\":\"/proj/lib/a.ex:2-3\"}]}]}}"
        );
    }
}
