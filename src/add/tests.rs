use super::*;
use crate::coverage_report::ReportError;
use crate::entry_checks::EntryCheckError;
use crate::excuse_hasher;
use crate::paths::DiscoveryError;
use crate::test_support::{Locked, TestDir};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

// Hashes of known blocks, established in the hasher tests.
const A: &str = "e6c632b61e96"; // the line `a`
const A_B: &str = "c60f8ba575c1"; // the lines `a` and `b`

// The frontmatter of the test projects takes the first five lines of the excuse
// file, so its first body line is line 6.
const FRONTMATTER: &str =
    "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

// `lib/a.ex`, line by line:
//   1 `x` covered, 2 `a` uncovered, 3 `b` uncovered, 4 `y` covered,
//   5 empty, 6 `c` uncovered, 7 `# note` not instrumented, 8 `d` uncovered,
//   9 spaces and a tab, 10 `z` covered.
// `lib/b.ex` exists but is not in the report.
const SOURCE: &str = "x\na\nb\ny\n\nc\n# note\nd\n  \t\nz\n";
const REPORT: &str =
    "SF:lib/a.ex\nDA:1,1\nDA:2,0\nDA:3,0\nDA:4,1\nDA:6,0\nDA:8,0\nDA:10,1\nend_of_record\n";

fn project(excuses: &str) -> TestDir {
    project_with(FRONTMATTER, excuses, REPORT)
}

fn project_with(frontmatter: &str, excuses: &str, report: &str) -> TestDir {
    let tmp = TestDir::new();
    tmp.file("proj/lib/a.ex", SOURCE);
    tmp.file("proj/lib/b.ex", "q\n");
    tmp.file("proj/cover/lcov.info", report);
    tmp.file("proj/test-excuses.txt", format!("{frontmatter}{excuses}"));
    tmp
}

fn options(cwd: &str, ranges: &[&str], reason: &str) -> AddOptions {
    AddOptions {
        cwd: cwd.to_string(),
        exfile: None,
        ranges: ranges.iter().map(|range| range.to_string()).collect(),
        reason: reason.to_string(),
        force: false,
    }
}

fn forced(cwd: &str, ranges: &[&str], reason: &str) -> AddOptions {
    AddOptions {
        force: true,
        ..options(cwd, ranges, reason)
    }
}

fn run_with(options: &AddOptions) -> (Result<AddResponse, Error>, Vec<Warning>) {
    let mut warnings = Vec::new();
    let result = add(options, &mut |warning| warnings.push(warning));
    (result, warnings)
}

fn run(options: &AddOptions) -> AddResponse {
    match run_with(options).0 {
        Ok(response) => response,
        Err(err) => panic!("add failed: {err:?}"),
    }
}

fn error(options: &AddOptions) -> Error {
    match run_with(options).0 {
        Err(err) => err,
        Ok(response) => panic!("expected an error, got {response:?}"),
    }
}

fn invalid_arguments(options: &AddOptions) -> String {
    match error(options) {
        Error::InvalidArguments { message } => message,
        other => panic!("expected invalid arguments, got {other:?}"),
    }
}

fn refused(options: &AddOptions) -> Vec<AddProblem> {
    match error(options) {
        Error::AddRefused { problems, .. } => problems,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn excuses(tmp: &TestDir) -> String {
    fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading the excuse file")
}

fn hash_of(content: &[u8], range: (u32, u32)) -> String {
    excuse_hasher::from_bytes(content)
        .hash_range(range)
        .expect("hashing a range of the test content")
}

fn range_text(path: &str, (start, end): (u32, u32)) -> String {
    if start == end {
        format!("{path}:{start}")
    } else {
        format!("{path}:{start}-{end}")
    }
}

fn added(
    range: &str,
    path: &str,
    (start, end): (u32, u32),
    hash: &str,
    reason: &str,
) -> AddedEntry {
    AddedEntry {
        range: range.to_string(),
        path: path.to_string(),
        start,
        end,
        hash: hash.to_string(),
        reason: reason.to_string(),
    }
}

// A problem on the range of an absolute path.
fn problem(path: &str, lines: (u32, u32), kind: AddProblemKind) -> AddProblem {
    AddProblem {
        range: range_text(path, lines),
        path: path.to_string(),
        start: lines.0,
        end: lines.1,
        kind,
    }
}

fn overlap(line: u32, path: &str, lines: (u32, u32)) -> AddProblemKind {
    AddProblemKind::Overlap {
        other: OtherEntry {
            line,
            range: range_text(path, lines),
        },
    }
}

fn overlap_in_request(path: &str, lines: (u32, u32)) -> AddProblemKind {
    AddProblemKind::OverlapInRequest {
        other: OtherRange {
            range: range_text(path, lines),
        },
    }
}

mod adding {
    use super::*;

    #[test]
    fn single_line_range() {
        let tmp = project("");
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:2"], "Debug helper"));
        assert_eq!(
            response,
            AddResponse {
                status: Status::Ok,
                excuse_file: "test-excuses.txt".to_string(),
                added: vec![added("lib/a.ex:2", "lib/a.ex", (2, 2), A, "Debug helper")],
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} Debug helper\n")
        );
    }

    #[test]
    fn multi_line_range() {
        let tmp = project("");
        let response = run(&options(
            &tmp.path("proj"),
            &["lib/a.ex:2-3"],
            "Unreachable",
        ));
        assert_eq!(
            response.added,
            vec![added(
                "lib/a.ex:2-3",
                "lib/a.ex",
                (2, 3),
                A_B,
                "Unreachable"
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} Unreachable\n")
        );
    }

    #[test]
    fn single_line_written_with_a_range_of_one_line() {
        let tmp = project("");
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:2-2"], "r"));
        assert_eq!(
            response.added,
            vec![added("lib/a.ex:2", "lib/a.ex", (2, 2), A, "r")]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} r\n")
        );
    }

    #[test]
    fn sign_and_leading_zeros_are_dropped() {
        let tmp = project("");
        run(&options(&tmp.path("proj"), &["lib/a.ex:+002-03"], "r"));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} r\n")
        );
    }

    #[test]
    fn not_instrumented_and_blank_lines_inside_a_range() {
        let tmp = project("");
        let hash = hash_of(SOURCE.as_bytes(), (5, 9));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:5-9"], "r"));
        assert_eq!(
            response.added,
            vec![added("lib/a.ex:5-9", "lib/a.ex", (5, 9), &hash, "r")]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:5-9       {hash} r\n")
        );
    }

    #[test]
    fn several_ranges_share_the_reason_and_are_written_sorted() {
        let tmp = project("");
        let hash_8 = hash_of(SOURCE.as_bytes(), (8, 8));
        let response = run(&options(
            &tmp.path("proj"),
            &["lib/a.ex:8", "lib/a.ex:2"],
            "Shared",
        ));
        assert_eq!(
            response.added,
            vec![
                added("lib/a.ex:8", "lib/a.ex", (8, 8), &hash_8, "Shared"),
                added("lib/a.ex:2", "lib/a.ex", (2, 2), A, "Shared"),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} Shared\n:8         {hash_8} Shared\n")
        );
    }

    #[test]
    fn adjacent_ranges_of_one_request() {
        let tmp = project("");
        let b = hash_of(SOURCE.as_bytes(), (3, 3));
        run(&options(
            &tmp.path("proj"),
            &["lib/a.ex:2", "lib/a.ex:3"],
            "r",
        ));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} r\n:3         {b} r\n")
        );
    }

    #[test]
    fn existing_entries_are_kept_and_sorted_with_the_new_ones() {
        let c = hash_of(SOURCE.as_bytes(), (6, 6));
        let tmp = project(&format!("lib/a.ex:6 {c} Old\n"));
        run(&options(&tmp.path("proj"), &["lib/a.ex:2"], "New"));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} New\n:6         {c} Old\n")
        );
    }

    #[test]
    fn comments_stay_with_their_entries() {
        let c = hash_of(SOURCE.as_bytes(), (6, 6));
        let tmp = project(&format!(
            "\n# about c\nlib/a.ex:6 {c} Old\n\n# at the end\n"
        ));
        run(&options(
            &tmp.path("proj"),
            &["lib/a.ex:8", "lib/a.ex:2"],
            "New",
        ));
        let d = hash_of(SOURCE.as_bytes(), (8, 8));
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:2         {A} New\n\n# about c\n:6         {c} Old\n:8         {d} New\n\n# at the end\n"
            )
        );
    }

    #[test]
    fn the_whole_file_is_normalized() {
        let c = hash_of(SOURCE.as_bytes(), (6, 6));
        let tmp = project("");
        let crlf_frontmatter = FRONTMATTER.replace('\n', "\r\n");
        tmp.file(
            "proj/test-excuses.txt",
            format!("\u{feff}{crlf_frontmatter}\r\n\r\n  lib/a.ex:6 \t {c}\t Old  \r\n"),
        );
        run(&options(&tmp.path("proj"), &["lib/a.ex:2"], "New"));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} New\n:6         {c} Old\n")
        );
    }

    #[test]
    fn frontmatter_is_kept_verbatim() {
        let frontmatter = "+++\n# configured by hand\nversion = 2\nformat   = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";
        let tmp = project_with(frontmatter, "", REPORT);
        run(&options(&tmp.path("proj"), &["lib/a.ex:2"], "r"));
        assert_eq!(
            excuses(&tmp),
            format!("{frontmatter}\nlib/a.ex\n:2         {A} r\n")
        );
    }
}

mod grouped_entries {
    use super::*;

    #[test]
    fn entry_joins_the_group_of_its_path() {
        let c = hash_of(SOURCE.as_bytes(), (6, 6));
        let tmp = project(&format!(
            "\nlib/a.ex\n# about c\n:6         {c} Old\n\nlib/b.ex\n:1         0123456789ab b\n"
        ));
        run(&options(&tmp.path("proj"), &["lib/a.ex:2-3"], "New"));
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} New\n\n# about c\n:6         {c} Old\n\nlib/b.ex\n:1         0123456789ab b\n"
            )
        );
    }

    #[test]
    fn version_1_file_becomes_version_2() {
        let c = hash_of(SOURCE.as_bytes(), (6, 6));
        let version_1 = FRONTMATTER.replace("version = 2", "version = 1");
        let tmp = project_with(&version_1, &format!("lib/a.ex:6 {c} Old\n"), REPORT);
        run(&options(&tmp.path("proj"), &["lib/a.ex:2"], "New"));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} New\n:6         {c} Old\n")
        );
    }

    #[test]
    fn path_separated_from_its_lines_is_not_a_requested_range() {
        let tmp = project("");
        for range in ["lib/a.ex", ":2"] {
            assert!(
                matches!(
                    run_with(&options(&tmp.path("proj"), &[range], "r")).0,
                    Err(Error::InvalidArguments { .. })
                ),
                "range {range:?}"
            );
        }
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }
}

mod reason {
    use super::*;

    fn added_reason(reason: &str) -> String {
        let tmp = project("");
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:2"], reason));
        let written = response.added[0].reason.clone();
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} {written}\n")
        );
        written
    }

    #[test]
    fn surrounding_whitespace_is_trimmed() {
        assert_eq!(added_reason(" \t Debug helper \n"), "Debug helper");
    }

    #[test]
    fn line_breaks_become_spaces() {
        assert_eq!(
            added_reason("first\r\nsecond\nthird\rfourth"),
            "first second third fourth"
        );
    }

    #[test]
    fn unicode_and_inner_spacing_are_kept() {
        assert_eq!(
            added_reason("Défensif —  jamais\tatteint"),
            "Défensif —  jamais\tatteint"
        );
    }

    #[test]
    fn a_reason_holding_a_colon_that_is_not_a_range() {
        assert_eq!(added_reason("see: the issue"), "see: the issue");
    }
}

mod arguments {
    use super::*;

    #[test]
    fn reason_that_parses_as_a_range_is_a_missing_reason() {
        let tmp = project("");
        let message = invalid_arguments(&options(&tmp.path("proj"), &["lib/a.ex:2"], "lib/a.ex:3"));
        assert_eq!(
            message,
            "the reason is missing: the last argument `lib/a.ex:3` is a range"
        );
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn reason_ending_with_a_line_number_is_a_missing_reason() {
        let tmp = project("");
        let message =
            invalid_arguments(&options(&tmp.path("proj"), &["lib/a.ex:2"], "see issue:12"));
        assert_eq!(
            message,
            "the reason is missing: the last argument `see issue:12` is a range"
        );
    }

    #[test]
    fn a_single_range_is_a_missing_reason() {
        let tmp = project("");
        let message = invalid_arguments(&options(&tmp.path("proj"), &[], "lib/a.ex:2"));
        assert_eq!(
            message,
            "the reason is missing: the last argument `lib/a.ex:2` is a range"
        );
    }

    #[test]
    fn no_range() {
        let tmp = project("");
        let message = invalid_arguments(&options(&tmp.path("proj"), &[], "Debug helper"));
        assert_eq!(message, "at least one range is required");
    }

    #[test]
    fn line_zero() {
        let tmp = project("");
        let message = invalid_arguments(&options(&tmp.path("proj"), &["lib/a.ex:0"], "r"));
        assert_eq!(message, "invalid range `lib/a.ex:0`: invalid line number");
    }

    #[test]
    fn end_before_start() {
        let tmp = project("");
        let message = invalid_arguments(&options(&tmp.path("proj"), &["lib/a.ex:3-2"], "r"));
        assert_eq!(
            message,
            "invalid range `lib/a.ex:3-2`: the end is before the start"
        );
    }

    #[test]
    fn the_first_invalid_range_is_named() {
        let tmp = project("");
        let message = invalid_arguments(&options(
            &tmp.path("proj"),
            &["lib/a.ex:2", "lib/a.ex", "lib/a.ex:3-2"],
            "r",
        ));
        assert_eq!(
            message,
            "invalid range `lib/a.ex`: expected `path:line` or `path:start-end`"
        );
    }

    #[test]
    fn empty_reason() {
        let tmp = project("");
        let message = invalid_arguments(&options(&tmp.path("proj"), &["lib/a.ex:2"], ""));
        assert_eq!(message, "the reason is empty");
    }

    #[test]
    fn whitespace_only_reason() {
        let tmp = project("");
        let message = invalid_arguments(&options(&tmp.path("proj"), &["lib/a.ex:2"], " \t\r\n "));
        assert_eq!(message, "the reason is empty");
    }

    #[test]
    fn unicode_whitespace_only_reason() {
        let tmp = project("");
        let message = invalid_arguments(&options(
            &tmp.path("proj"),
            &["lib/a.ex:2"],
            "\u{a0}\u{2003}\u{3000}",
        ));
        assert_eq!(message, "the reason is empty");
    }

    #[test]
    fn invalid_range_comes_before_an_empty_reason() {
        let tmp = project("");
        let message = invalid_arguments(&options(&tmp.path("proj"), &["lib/a.ex:0"], ""));
        assert_eq!(message, "invalid range `lib/a.ex:0`: invalid line number");
    }

    #[test]
    fn arguments_are_checked_before_anything_is_read() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("empty");
        let message = invalid_arguments(&options(&cwd, &[], "Debug helper"));
        assert_eq!(message, "at least one range is required");
    }

    #[test]
    fn quoted_range() {
        let tmp = project("");
        tmp.file("proj/lib/my file.ex", "a\n");
        let response = run(&forced(&tmp.path("proj"), &["\"lib/my file.ex\":1"], "r"));
        assert_eq!(
            response.added,
            vec![added(
                "\"lib/my file.ex\":1",
                "lib/my file.ex",
                (1, 1),
                A,
                "r"
            )]
        );
    }
}

mod paths {
    use super::*;

    #[test]
    fn ranges_are_relative_to_the_current_directory() {
        let tmp = project("");
        let response = run(&options(&tmp.path("proj/lib"), &["a.ex:2"], "r"));
        assert_eq!(
            response,
            AddResponse {
                status: Status::Ok,
                excuse_file: "../test-excuses.txt".to_string(),
                added: vec![added("a.ex:2", "a.ex", (2, 2), A, "r")],
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} r\n")
        );
    }

    #[test]
    fn dot_segments_are_resolved() {
        let tmp = project("");
        let response = run(&options(&tmp.path("proj"), &["./lib/../lib/./a.ex:2"], "r"));
        assert_eq!(
            response.added,
            vec![added("lib/a.ex:2", "lib/a.ex", (2, 2), A, "r")]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} r\n")
        );
    }

    #[test]
    fn absolute_path_inside_the_root() {
        let tmp = project("");
        let range = format!("{}:2", tmp.path("proj/lib/a.ex"));
        let response = run(&options(&tmp.path("proj"), &[&range], "r"));
        assert_eq!(
            response.added,
            vec![added("lib/a.ex:2", "lib/a.ex", (2, 2), A, "r")]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} r\n")
        );
    }

    #[test]
    fn path_with_spaces_is_written_quoted() {
        let tmp = project("");
        tmp.file("proj/lib/my file.ex", "a\n");
        let response = run(&forced(&tmp.path("proj"), &["lib/my file.ex:1"], "r"));
        assert_eq!(
            response.added,
            vec![added(
                "\"lib/my file.ex\":1",
                "lib/my file.ex",
                (1, 1),
                A,
                "r"
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\n\"lib/my file.ex\"\n:1         {A} r\n")
        );
    }

    #[test]
    fn path_with_a_hash_sign_is_written_quoted() {
        let tmp = project("");
        tmp.file("proj/lib/a#b.ex", "a\n");
        run(&forced(&tmp.path("proj"), &["lib/a#b.ex:1"], "r"));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\n\"lib/a#b.ex\"\n:1         {A} r\n")
        );
    }

    #[test]
    fn unicode_path() {
        let tmp = project("");
        tmp.file("proj/lib/été.ex", "a\n");
        let response = run(&forced(&tmp.path("proj"), &["lib/été.ex:1"], "r"));
        assert_eq!(
            response.added,
            vec![added("lib/été.ex:1", "lib/été.ex", (1, 1), A, "r")]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/été.ex\n:1         {A} r\n")
        );
    }

    #[test]
    fn excuse_file_given_with_the_exfile_option() {
        let tmp = project("");
        let cwd = tmp.dir("elsewhere");
        let options = AddOptions {
            exfile: Some("../proj/test-excuses.txt".to_string()),
            ..options(&cwd, &["../proj/lib/a.ex:2"], "r")
        };
        let response = run(&options);
        assert_eq!(
            response,
            AddResponse {
                status: Status::Ok,
                excuse_file: "../proj/test-excuses.txt".to_string(),
                added: vec![added(
                    "../proj/lib/a.ex:2",
                    "../proj/lib/a.ex",
                    (2, 2),
                    A,
                    "r"
                )],
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} r\n")
        );
    }

    #[test]
    fn symlink_to_a_file_is_written_under_its_own_name() {
        let tmp = project("");
        symlink(tmp.path("proj/lib/a.ex"), tmp.path("proj/lib/link.ex")).expect("a symlink");
        let response = run(&forced(&tmp.path("proj"), &["lib/link.ex:2"], "r"));
        assert_eq!(
            response.added,
            vec![added("lib/link.ex:2", "lib/link.ex", (2, 2), A, "r")]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/link.ex\n:2         {A} r\n")
        );
    }
}

mod source_files {
    use super::*;

    fn add_in(content: &[u8], range: &str) -> Result<AddResponse, Error> {
        let tmp = project("");
        tmp.file("proj/lib/s.ex", content);
        run_with(&forced(&tmp.path("proj"), &[range], "r")).0
    }

    fn hash_added(content: &[u8], range: &str) -> String {
        match add_in(content, range) {
            Ok(response) => response.added[0].hash.clone(),
            Err(err) => panic!("add failed: {err:?}"),
        }
    }

    fn problems_of(content: &[u8], range: &str) -> Vec<AddProblemKind> {
        match add_in(content, range) {
            Err(Error::AddRefused { problems, .. }) => {
                problems.into_iter().map(|problem| problem.kind).collect()
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn crlf_and_trailing_whitespace_do_not_change_the_hash() {
        assert_eq!(hash_added(b"x\r\na \t\r\nb\r\n", "lib/s.ex:2-3"), A_B);
    }

    #[test]
    fn leading_bom_is_ignored() {
        assert_eq!(hash_added(b"\xef\xbb\xbfa\nb\n", "lib/s.ex:1"), A);
    }

    #[test]
    fn last_line_without_a_newline() {
        assert_eq!(hash_added(b"x\na", "lib/s.ex:2"), A);
        assert_eq!(
            problems_of(b"x\na", "lib/s.ex:3"),
            vec![AddProblemKind::PastEndOfFile { file_lines: 2 }]
        );
    }

    #[test]
    fn content_that_is_not_utf8() {
        let content = b"x\n\xff\xfe\n";
        assert_eq!(hash_added(content, "lib/s.ex:2"), hash_of(content, (2, 2)));
    }

    #[test]
    fn indentation_is_part_of_the_hash() {
        assert_ne!(hash_added(b"  a\n", "lib/s.ex:1"), A);
    }

    #[test]
    fn empty_file() {
        assert_eq!(
            problems_of(b"", "lib/s.ex:1"),
            vec![AddProblemKind::PastEndOfFile { file_lines: 0 }]
        );
    }

    #[test]
    fn vertical_tab_is_content() {
        assert_eq!(
            hash_added(b"\x0b\n", "lib/s.ex:1"),
            hash_of(b"\x0b\n", (1, 1))
        );
    }

    #[test]
    fn crlf_blank_lines() {
        assert_eq!(
            problems_of(b"\r\n \r\n", "lib/s.ex:1-2"),
            vec![AddProblemKind::Blank]
        );
    }

    #[test]
    fn form_feed_is_whitespace() {
        assert_eq!(
            problems_of(b"\x0c\n", "lib/s.ex:1"),
            vec![AddProblemKind::Blank]
        );
    }
}

mod problems {
    use super::*;
    use AddProblemKind::*;

    #[test]
    fn outside_the_root() {
        let tmp = project("");
        let other = tmp.file("other/a.ex", SOURCE);
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["../other/a.ex:2"], "r")),
            vec![problem(&other, (2, 2), OutsideRoot)]
        );
    }

    #[test]
    fn the_root_itself() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &[".:1"], "r")),
            vec![problem(&tmp.path("proj"), (1, 1), OutsideRoot)]
        );
    }

    #[test]
    fn absolute_path_elsewhere() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["/elsewhere/a.ex:1"], "r")),
            vec![problem("/elsewhere/a.ex", (1, 1), OutsideRoot)]
        );
    }

    #[test]
    fn directory() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib:1"], "r")),
            vec![problem(&tmp.path("proj/lib"), (1, 1), NotAFile)]
        );
    }

    #[test]
    fn trailing_slash() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex/:1"], "r")),
            vec![problem(&tmp.path("proj/lib/a.ex/"), (1, 1), NotAFile)]
        );
    }

    #[test]
    fn missing_file() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/nope.ex:1"], "r")),
            vec![problem(&tmp.path("proj/lib/nope.ex"), (1, 1), MissingFile)]
        );
    }

    #[test]
    fn path_through_a_file() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex/x.ex:1"], "r")),
            vec![problem(
                &tmp.path("proj/lib/a.ex/x.ex"),
                (1, 1),
                MissingFile
            )]
        );
    }

    #[test]
    fn broken_symlink() {
        let tmp = project("");
        symlink(
            tmp.path("proj/lib/nowhere.ex"),
            tmp.path("proj/lib/gone.ex"),
        )
        .expect("a symlink");
        assert_eq!(
            refused(&forced(&tmp.path("proj"), &["lib/gone.ex:1"], "r")),
            vec![problem(&tmp.path("proj/lib/gone.ex"), (1, 1), MissingFile)]
        );
    }

    #[test]
    fn past_the_end_of_the_file() {
        let tmp = project("");
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:11"], "r")),
            vec![problem(&path, (11, 11), PastEndOfFile { file_lines: 10 })]
        );
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:8-11"], "r")),
            vec![problem(&path, (8, 11), PastEndOfFile { file_lines: 10 })]
        );
    }

    #[test]
    fn last_line_of_the_file() {
        let tmp = project("");
        let response = run(&forced(&tmp.path("proj"), &["lib/a.ex:10"], "r"));
        assert_eq!(response.added[0].hash, hash_of(SOURCE.as_bytes(), (10, 10)));
    }

    #[test]
    fn largest_line_number() {
        let tmp = project("");
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:4294967295"], "r")),
            vec![problem(
                &path,
                (u32::MAX, u32::MAX),
                PastEndOfFile { file_lines: 10 }
            )]
        );
    }

    #[test]
    fn empty_line() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:5"], "r")),
            vec![problem(&tmp.path("proj/lib/a.ex"), (5, 5), Blank)]
        );
    }

    #[test]
    fn whitespace_only_line() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:9"], "r")),
            vec![problem(&tmp.path("proj/lib/a.ex"), (9, 9), Blank)]
        );
    }

    #[test]
    fn blank_lines_listed_as_uncovered() {
        let report = "SF:lib/a.ex\nDA:2,0\nDA:5,0\nend_of_record\n";
        let tmp = project_with(FRONTMATTER, "", report);
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:5"], "r")),
            vec![problem(&tmp.path("proj/lib/a.ex"), (5, 5), Blank)]
        );
    }

    #[test]
    fn blank_is_refused_with_force() {
        let tmp = project("");
        assert_eq!(
            refused(&forced(&tmp.path("proj"), &["lib/a.ex:9"], "r")),
            vec![problem(&tmp.path("proj/lib/a.ex"), (9, 9), Blank)]
        );
    }

    #[test]
    fn covered_line() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:1"], "r")),
            vec![problem(
                &tmp.path("proj/lib/a.ex"),
                (1, 1),
                Covered { covered: vec![1] }
            )]
        );
    }

    #[test]
    fn covered_lines_among_uncovered_ones() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:1-10"], "r")),
            vec![problem(
                &tmp.path("proj/lib/a.ex"),
                (1, 10),
                Covered {
                    covered: vec![1, 4, 10]
                }
            )]
        );
    }

    #[test]
    fn covered_is_accepted_with_force() {
        let tmp = project("");
        let response = run(&forced(&tmp.path("proj"), &["lib/a.ex:1-4"], "r"));
        let hash = hash_of(SOURCE.as_bytes(), (1, 4));
        assert_eq!(
            response.added,
            vec![added("lib/a.ex:1-4", "lib/a.ex", (1, 4), &hash, "r")]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:1-4       {hash} r\n")
        );
    }

    #[test]
    fn only_not_instrumented_lines() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:7"], "r")),
            vec![problem(&tmp.path("proj/lib/a.ex"), (7, 7), NothingToExcuse)]
        );
    }

    #[test]
    fn file_absent_from_the_report() {
        let tmp = project("");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/b.ex:1"], "r")),
            vec![problem(&tmp.path("proj/lib/b.ex"), (1, 1), NothingToExcuse)]
        );
    }

    #[test]
    fn nothing_to_excuse_is_accepted_with_force() {
        let tmp = project("");
        let response = run(&forced(&tmp.path("proj"), &["lib/b.ex:1"], "r"));
        assert_eq!(response.added[0].path, "lib/b.ex");
    }

    #[test]
    fn a_range_has_only_its_first_problem() {
        let tmp = project("");
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:9-11"], "r")),
            vec![problem(&path, (9, 11), PastEndOfFile { file_lines: 10 })]
        );
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:4-5"], "r")),
            vec![problem(&path, (4, 5), Covered { covered: vec![4] })]
        );
    }

    #[test]
    fn every_range_is_reported() {
        let tmp = project("");
        let a = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(
                &tmp.path("proj"),
                &["lib/a.ex:1", "lib/a.ex:2", "lib/nope.ex:1", "lib/a.ex:5"],
                "r"
            )),
            vec![
                problem(&a, (1, 1), Covered { covered: vec![1] }),
                problem(&tmp.path("proj/lib/nope.ex"), (1, 1), MissingFile),
                problem(&a, (5, 5), Blank),
            ]
        );
    }

    #[test]
    fn path_needing_quotes_in_a_problem() {
        let tmp = project("");
        let path = tmp.path("proj/lib/my file.ex");
        let problems = refused(&options(&tmp.path("proj"), &["lib/my file.ex:1"], "r"));
        assert_eq!(
            problems,
            vec![AddProblem {
                range: format!("\"{path}\":1"),
                path: path.clone(),
                start: 1,
                end: 1,
                kind: MissingFile,
            }]
        );
    }
}

mod overlaps {
    use super::*;
    use AddProblemKind::*;

    #[test]
    fn with_an_existing_entry() {
        let tmp = project(&format!("lib/a.ex:2-3 {A_B} Old\n"));
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:3"], "r")),
            vec![problem(&path, (3, 3), overlap(6, &path, (2, 3)))]
        );
    }

    #[test]
    fn exactly_the_range_of_an_existing_entry() {
        let tmp = project(&format!("lib/a.ex:2-3 {A_B} Old\n"));
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:2-3"], "r")),
            vec![problem(&path, (2, 3), overlap(6, &path, (2, 3)))]
        );
    }

    #[test]
    fn range_containing_an_existing_entry() {
        let tmp = project("lib/a.ex:3 0123456789ab Old\n");
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:2-3"], "r")),
            vec![problem(&path, (2, 3), overlap(6, &path, (3, 3)))]
        );
    }

    #[test]
    fn adjacent_to_an_existing_entry() {
        let tmp = project(&format!("lib/a.ex:2 {A} Old\n"));
        let b = hash_of(SOURCE.as_bytes(), (3, 3));
        run(&options(&tmp.path("proj"), &["lib/a.ex:3"], "New"));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} Old\n:3         {b} New\n")
        );
    }

    #[test]
    fn with_a_stale_entry() {
        let tmp = project("lib/a.ex:2 0123456789ab Stale\n");
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:2"], "r")),
            vec![problem(&path, (2, 2), overlap(6, &path, (2, 2)))]
        );
    }

    #[test]
    fn with_an_entry_whose_file_is_gone() {
        let tmp = project("lib/gone.ex:1-3 0123456789ab Gone\n");
        let path = tmp.path("proj/lib/gone.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/gone.ex:2"], "r")),
            vec![
                problem(&path, (2, 2), MissingFile),
                problem(&path, (2, 2), overlap(6, &path, (1, 3))),
            ]
        );
    }

    #[test]
    fn with_an_entry_spelled_differently() {
        let tmp = project(&format!("./lib/../lib/a.ex:2 {A} Old\n"));
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj/lib"), &["a.ex:2"], "r")),
            vec![problem(&path, (2, 2), overlap(6, &path, (2, 2)))]
        );
    }

    #[test]
    fn entries_of_other_files_do_not_overlap() {
        let tmp = project("lib/b.ex:2 0123456789ab Past the end of its file\n");
        run(&options(&tmp.path("proj"), &["lib/a.ex:2"], "New"));
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:2         {A} New\n\nlib/b.ex\n:2         0123456789ab Past the end of its file\n"
            )
        );
    }

    #[test]
    fn several_existing_entries_in_file_order() {
        let c = hash_of(SOURCE.as_bytes(), (6, 6));
        let tmp = project(&format!("lib/a.ex:6 {c} Old\nlib/a.ex:2 {A} Old\n"));
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:2-6"], "r")),
            vec![
                problem(&path, (2, 6), Covered { covered: vec![4] }),
                problem(&path, (2, 6), overlap(6, &path, (6, 6))),
                problem(&path, (2, 6), overlap(7, &path, (2, 2))),
            ]
        );
    }

    #[test]
    fn line_of_an_entry_after_comments_and_blank_lines() {
        let tmp = project(&format!("\n# a comment\n\nlib/a.ex:2 {A} Old\n"));
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(&tmp.path("proj"), &["lib/a.ex:2"], "r")),
            vec![problem(&path, (2, 2), overlap(9, &path, (2, 2)))]
        );
    }

    #[test]
    fn between_ranges_of_the_request() {
        let tmp = project("");
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(
                &tmp.path("proj"),
                &["lib/a.ex:2", "lib/a.ex:2-3"],
                "r"
            )),
            vec![problem(&path, (2, 2), overlap_in_request(&path, (2, 3)))]
        );
    }

    #[test]
    fn same_range_twice() {
        let tmp = project("");
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(
                &tmp.path("proj"),
                &["lib/a.ex:2", "lib/a.ex:2"],
                "r"
            )),
            vec![problem(&path, (2, 2), overlap_in_request(&path, (2, 2)))]
        );
    }

    #[test]
    fn three_identical_ranges_give_three_pairs() {
        let tmp = project("");
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(
                &tmp.path("proj"),
                &["lib/a.ex:2", "lib/a.ex:2", "lib/a.ex:2"],
                "r"
            )),
            vec![
                problem(&path, (2, 2), overlap_in_request(&path, (2, 2))),
                problem(&path, (2, 2), overlap_in_request(&path, (2, 2))),
                problem(&path, (2, 2), overlap_in_request(&path, (2, 2))),
            ]
        );
    }

    #[test]
    fn ranges_of_the_request_spelled_differently() {
        let tmp = project("");
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(
                &tmp.path("proj"),
                &["lib/a.ex:2", "./lib/a.ex:2"],
                "r"
            )),
            vec![problem(&path, (2, 2), overlap_in_request(&path, (2, 2)))]
        );
    }

    #[test]
    fn ranges_of_the_request_in_other_files_do_not_overlap() {
        let tmp = project("");
        tmp.file("proj/lib/c.ex", SOURCE);
        run(&forced(
            &tmp.path("proj"),
            &["lib/a.ex:2", "lib/c.ex:2"],
            "r",
        ));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} r\n\nlib/c.ex\n:2         {A} r\n")
        );
    }

    #[test]
    fn problems_follow_the_order_of_the_ranges() {
        let b = hash_of(SOURCE.as_bytes(), (3, 3));
        let tmp = project(&format!("lib/a.ex:3 {b} Old\n"));
        let path = tmp.path("proj/lib/a.ex");
        assert_eq!(
            refused(&options(
                &tmp.path("proj"),
                &["lib/a.ex:1-3", "lib/a.ex:2", "lib/nope.ex:1"],
                "r"
            )),
            vec![
                problem(&path, (1, 3), Covered { covered: vec![1] }),
                problem(&path, (1, 3), overlap(6, &path, (3, 3))),
                problem(&path, (1, 3), overlap_in_request(&path, (2, 2))),
                problem(&tmp.path("proj/lib/nope.ex"), (1, 1), MissingFile),
            ]
        );
    }
}

mod all_or_nothing {
    use super::*;

    #[test]
    fn nothing_is_written_when_one_range_is_refused() {
        let tmp = project("");
        let original = format!(
            "{}\r\n  lib/a.ex:8   0123456789ab   Old\r\n",
            FRONTMATTER.replace('\n', "\r\n")
        );
        tmp.file("proj/test-excuses.txt", &original);
        let problems = refused(&options(
            &tmp.path("proj"),
            &["lib/a.ex:2", "lib/a.ex:1"],
            "r",
        ));
        assert_eq!(problems.len(), 1);
        assert_eq!(excuses(&tmp), original);
    }

    #[test]
    fn refusal_names_the_excuse_file() {
        let tmp = project("");
        match error(&options(&tmp.path("proj/lib"), &["a.ex:1"], "r")) {
            Error::AddRefused { path, problems } => {
                assert_eq!(path, tmp.path("proj/test-excuses.txt"));
                assert_eq!(problems.len(), 1);
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
}

mod coverage_report {
    use super::*;

    #[test]
    fn force_needs_no_report_configuration() {
        let tmp = project_with("+++\nversion = 2\n+++\n", "", REPORT);
        run(&forced(&tmp.path("proj"), &["lib/a.ex:1"], "r"));
        let x = hash_of(SOURCE.as_bytes(), (1, 1));
        assert_eq!(
            excuses(&tmp),
            format!("+++\nversion = 2\n+++\n\nlib/a.ex\n:1         {x} r\n")
        );
    }

    #[test]
    fn force_does_not_read_the_report() {
        let tmp = project("");
        fs::remove_file(tmp.path("proj/cover/lcov.info")).expect("removing the report");
        run(&forced(&tmp.path("proj"), &["lib/a.ex:2"], "r"));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} r\n")
        );
    }

    #[test]
    fn report_not_configured() {
        let tmp = project_with("+++\nversion = 2\n+++\n", "", REPORT);
        assert!(matches!(
            error(&options(&tmp.path("proj"), &["lib/a.ex:2"], "r")),
            Error::Report(ReportError::NotConfigured { .. })
        ));
        assert_eq!(excuses(&tmp), "+++\nversion = 2\n+++\n");
    }

    #[test]
    fn report_errors_come_before_the_problems_of_the_ranges() {
        let tmp = project("");
        fs::remove_file(tmp.path("proj/cover/lcov.info")).expect("removing the report");
        match error(&options(&tmp.path("proj"), &["lib/nope.ex:1"], "r")) {
            Error::Report(ReportError::NotFound { path }) => {
                assert_eq!(path, tmp.path("proj/cover/lcov.info"))
            }
            other => panic!("expected a missing report, got {other:?}"),
        }
    }

    #[test]
    fn report_paths_are_resolved_like_the_ranges() {
        let report = "SF:./lib/../lib/a.ex\nDA:2,0\nend_of_record\n";
        let tmp = project_with(FRONTMATTER, "", report);
        run(&options(&tmp.path("proj/lib"), &["a.ex:2"], "r"));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {A} r\n")
        );
    }
}

mod warnings {
    use super::*;

    const UNKNOWN: &str =
        "+++\nversion = 2\ncolour = true\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

    fn unknown(key: &str) -> Warning {
        Warning::UnknownFrontmatterKey {
            key: key.to_string(),
        }
    }

    #[test]
    fn unknown_keys_are_warned() {
        let tmp = project_with(UNKNOWN, "", REPORT);
        let (result, warnings) = run_with(&options(&tmp.path("proj"), &["lib/a.ex:2"], "r"));
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(warnings, vec![unknown("colour")]);
    }

    #[test]
    fn warnings_are_sent_before_a_refusal() {
        let tmp = project_with(UNKNOWN, "", REPORT);
        let (result, warnings) = run_with(&options(&tmp.path("proj"), &["lib/a.ex:1"], "r"));
        assert!(
            matches!(result, Err(Error::AddRefused { .. })),
            "{result:?}"
        );
        assert_eq!(warnings, vec![unknown("colour")]);
    }

    #[test]
    fn no_warning_on_an_argument_error() {
        let tmp = project_with(UNKNOWN, "", REPORT);
        let (result, warnings) = run_with(&options(&tmp.path("proj"), &[], "r"));
        assert!(
            matches!(result, Err(Error::InvalidArguments { .. })),
            "{result:?}"
        );
        assert_eq!(warnings, vec![]);
    }
}

mod errors {
    use super::*;

    #[test]
    fn no_excuse_file_above_the_current_directory() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj/lib");
        match error(&options(&cwd, &["a.ex:1"], "r")) {
            Error::Discovery(DiscoveryError::NotFound { start }) => assert_eq!(start, cwd),
            other => panic!("expected no excuse file, got {other:?}"),
        }
    }

    #[test]
    fn exfile_option_to_a_missing_file() {
        let tmp = project("");
        let options = AddOptions {
            exfile: Some("nope.txt".to_string()),
            ..options(&tmp.path("proj"), &["lib/a.ex:2"], "r")
        };
        match error(&options) {
            Error::ExcuseFileMissing { path } => assert_eq!(path, tmp.path("proj/nope.txt")),
            other => panic!("expected a missing excuse file, got {other:?}"),
        }
    }

    #[test]
    fn invalid_excuse_file_is_left_untouched() {
        let tmp = project("lib/a.ex:2 not-a-hash Old\n");
        let before = excuses(&tmp);
        match error(&options(&tmp.path("proj"), &["lib/a.ex:3"], "r")) {
            Error::ExcuseFileInvalid { path, .. } => {
                assert_eq!(path, tmp.path("proj/test-excuses.txt"))
            }
            other => panic!("expected an invalid excuse file, got {other:?}"),
        }
        assert_eq!(excuses(&tmp), before);
    }

    #[test]
    fn unreadable_excuse_file() {
        let tmp = project("");
        let path = tmp.path("proj/test-excuses.txt");
        let _locked = Locked::new(&path);
        let result = run_with(&options(&tmp.path("proj"), &["lib/a.ex:2"], "r")).0;
        if fs::read(&path).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match result {
            Err(Error::ExcuseFileUnreadable {
                path: unreadable, ..
            }) => {
                assert_eq!(unreadable, path)
            }
            other => panic!("expected an unreadable excuse file, got {other:?}"),
        }
    }

    #[test]
    fn unreadable_source_file() {
        let tmp = project("");
        let source = tmp.path("proj/lib/a.ex");
        let _locked = Locked::new(&source);
        let result = run_with(&options(&tmp.path("proj"), &["lib/a.ex:2"], "r")).0;
        if fs::read(&source).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match result {
            Err(Error::Source(EntryCheckError::Unreadable { path, .. })) => {
                assert_eq!(path, source)
            }
            other => panic!("expected an unreadable source, got {other:?}"),
        }
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn read_only_excuse_file() {
        let tmp = project("");
        let path = tmp.path("proj/test-excuses.txt");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).expect("read-only");
        let result = run_with(&options(&tmp.path("proj"), &["lib/a.ex:2"], "r")).0;
        if fs::File::options().write(true).open(&path).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match result {
            Err(Error::ExcuseFileUnwritable {
                path: unwritable,
                source,
            }) => {
                assert_eq!(unwritable, path);
                assert_eq!(source.kind(), std::io::ErrorKind::PermissionDenied);
            }
            other => panic!("expected an unwritable excuse file, got {other:?}"),
        }
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }
}

mod json {
    use super::*;
    use serde_json::{Value, json};

    fn encoded<T: serde::Serialize>(value: &T) -> Value {
        serde_json::to_value(value).expect("encoding")
    }

    fn response() -> AddResponse {
        AddResponse {
            status: Status::Ok,
            excuse_file: "test-excuses.txt".to_string(),
            added: vec![
                added("lib/a.ex:3", "lib/a.ex", (3, 3), A, "Debug helper"),
                added(
                    "\"my file.ex\":2-4",
                    "my file.ex",
                    (2, 4),
                    A_B,
                    "Unreachable",
                ),
            ],
        }
    }

    fn located(kind: AddProblemKind) -> AddProblem {
        problem("/proj/lib/a.ex", (10, 12), kind)
    }

    fn located_json(kind: &str) -> Value {
        json!({
            "kind": kind,
            "range": "/proj/lib/a.ex:10-12",
            "path": "/proj/lib/a.ex",
            "start": 10,
            "end": 12,
        })
    }

    fn with(mut value: Value, key: &str, field: Value) -> Value {
        value[key] = field;
        value
    }

    #[test]
    fn response_with_its_entries() {
        assert_eq!(
            encoded(&response()),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "added": [
                    {"range": "lib/a.ex:3", "path": "lib/a.ex", "start": 3, "end": 3,
                     "hash": A, "reason": "Debug helper"},
                    {"range": "\"my file.ex\":2-4", "path": "my file.ex", "start": 2, "end": 4,
                     "hash": A_B, "reason": "Unreachable"},
                ],
            })
        );
    }

    #[test]
    fn keys_of_the_response_are_written_in_a_fixed_order() {
        let response = AddResponse {
            added: vec![added("lib/a.ex:3", "lib/a.ex", (3, 3), A, "r")],
            ..response()
        };
        assert_eq!(
            serde_json::to_string(&response).expect("encoding"),
            "{\"status\":\"ok\",\"excuse_file\":\"test-excuses.txt\",\"added\":[{\"range\":\"lib/a.ex:3\",\"path\":\"lib/a.ex\",\"start\":3,\"end\":3,\"hash\":\"e6c632b61e96\",\"reason\":\"r\"}]}"
        );
    }

    #[test]
    fn problems_without_fields_of_their_own() {
        let kinds = [
            (AddProblemKind::OutsideRoot, "outside_root"),
            (AddProblemKind::NotAFile, "not_a_file"),
            (AddProblemKind::MissingFile, "missing_file"),
            (AddProblemKind::Blank, "blank"),
            (AddProblemKind::NothingToExcuse, "nothing_to_excuse"),
        ];
        for (kind, name) in kinds {
            assert_eq!(encoded(&located(kind)), located_json(name));
        }
    }

    #[test]
    fn past_the_end_of_the_file() {
        assert_eq!(
            encoded(&located(AddProblemKind::PastEndOfFile { file_lines: 9 })),
            with(located_json("past_end_of_file"), "file_lines", json!(9))
        );
    }

    #[test]
    fn covered() {
        assert_eq!(
            encoded(&located(AddProblemKind::Covered {
                covered: vec![10, 12]
            })),
            with(located_json("covered"), "covered", json!([10, 12]))
        );
    }

    #[test]
    fn overlap_names_the_line_and_range_of_the_entry() {
        assert_eq!(
            encoded(&located(overlap(15, "/proj/lib/a.ex", (12, 12)))),
            with(
                located_json("overlap"),
                "other",
                json!({"line": 15, "range": "/proj/lib/a.ex:12"})
            )
        );
    }

    #[test]
    fn overlap_in_request_names_the_other_range() {
        assert_eq!(
            encoded(&located(overlap_in_request("/proj/lib/a.ex", (11, 14)))),
            with(
                located_json("overlap_in_request"),
                "other",
                json!({"range": "/proj/lib/a.ex:11-14"})
            )
        );
    }

    #[test]
    fn keys_of_a_problem_are_written_in_a_fixed_order() {
        assert_eq!(
            serde_json::to_string(&located(overlap(15, "/proj/lib/a.ex", (12, 12))))
                .expect("encoding"),
            "{\"kind\":\"overlap\",\"range\":\"/proj/lib/a.ex:10-12\",\"path\":\"/proj/lib/a.ex\",\"start\":10,\"end\":12,\"other\":{\"line\":15,\"range\":\"/proj/lib/a.ex:12\"}}"
        );
        assert_eq!(
            serde_json::to_string(&located(AddProblemKind::Covered { covered: vec![10] }))
                .expect("encoding"),
            "{\"kind\":\"covered\",\"range\":\"/proj/lib/a.ex:10-12\",\"path\":\"/proj/lib/a.ex\",\"start\":10,\"end\":12,\"covered\":[10]}"
        );
    }
}
