use super::*;
use crate::paths::DiscoveryError;
use crate::test_support::{Locked, TestDir};
use std::fs;
use std::os::unix::fs::symlink;

// Hashes of known blocks, established in the hasher tests.
const A: &str = "e6c632b61e96"; // the line `a`
const A_B: &str = "c60f8ba575c1"; // the lines `a` and `b`
const BLANK: &str = "2d06800538d3"; // an empty line
const INDENTED: &str = "4dc1c286ea52"; // the lines `  a` and `\tb`
const NOT_UTF8: &str = "56e8c7c3d388"; // the bytes FF FE

// Hashes that match no code of the test projects.
const OLD: &str = "000000000000";
const OLDER: &str = "999999999999";

// The frontmatter of the test projects takes the first five lines of the excuse
// file, so its first body line is line 6. The report it configures does not
// exist: `rehash` never reads it.
const FRONTMATTER: &str =
    "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

// `lib/a.ex` holds `a`, `b`, `a`: lines 1-2 hash to A_B, lines 1 and 3 to A.
// `lib/b.ex` holds `a`.
fn project(body: &str) -> TestDir {
    let tmp = TestDir::new();
    tmp.file("proj/lib/a.ex", "a\nb\na\n");
    tmp.file("proj/lib/b.ex", "a\n");
    tmp.file("proj/test-excuses.txt", format!("{FRONTMATTER}{body}"));
    tmp
}

fn options(cwd: &str, ranges: &[&str]) -> RehashOptions {
    RehashOptions {
        cwd: cwd.to_string(),
        exfile: None,
        target: RehashTarget::Ranges(ranges.iter().map(|range| range.to_string()).collect()),
    }
}

fn all(cwd: &str) -> RehashOptions {
    RehashOptions {
        cwd: cwd.to_string(),
        exfile: None,
        target: RehashTarget::All,
    }
}

fn in_file(cwd: &str, path: &str) -> RehashOptions {
    RehashOptions {
        cwd: cwd.to_string(),
        exfile: None,
        target: RehashTarget::In(path.to_string()),
    }
}

fn run_with(options: &RehashOptions) -> (Result<RehashResponse, Error>, Vec<Warning>) {
    let mut warnings = Vec::new();
    let result = rehash(options, &mut |warning| warnings.push(warning));
    (result, warnings)
}

fn run(options: &RehashOptions) -> RehashResponse {
    match run_with(options).0 {
        Ok(response) => response,
        Err(err) => panic!("rehash failed: {err:?}"),
    }
}

fn error(options: &RehashOptions) -> Error {
    match run_with(options).0 {
        Err(err) => err,
        Ok(response) => panic!("expected an error, got {response:?}"),
    }
}

fn invalid_arguments(options: &RehashOptions) -> String {
    match error(options) {
        Error::InvalidArguments { message } => message,
        other => panic!("expected invalid arguments, got {other:?}"),
    }
}

fn refused(options: &RehashOptions) -> (String, Vec<RehashProblem>) {
    match error(options) {
        Error::RehashRefused { path, problems } => (path, problems),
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

fn rehashed(entry: EntryRef, previous_hash: &str) -> RehashedEntry {
    RehashedEntry {
        entry,
        previous_hash: previous_hash.to_string(),
    }
}

fn unchanged(line: u32, range: &str) -> OtherEntry {
    OtherEntry {
        line,
        range: range.to_string(),
    }
}

fn not_found(path: &str, lines: (u32, u32)) -> RehashProblem {
    RehashProblem::RangeNotFound(RangeNotFound::NotFound {
        range: range_text(path, lines),
        path: path.to_string(),
        start: lines.0,
        end: lines.1,
    })
}

fn overlap(path: &str, lines: (u32, u32), entries: &[(u32, &str)]) -> RehashProblem {
    RehashProblem::RangeNotFound(RangeNotFound::Overlap {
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
    })
}

fn outside_root(entry: EntryRef) -> RehashProblem {
    RehashProblem::Entry(RehashEntryProblem::OutsideRoot { entry })
}

fn not_a_file(entry: EntryRef) -> RehashProblem {
    RehashProblem::Entry(RehashEntryProblem::NotAFile { entry })
}

fn missing_file(entry: EntryRef) -> RehashProblem {
    RehashProblem::Entry(RehashEntryProblem::MissingFile { entry })
}

fn past_end_of_file(entry: EntryRef, file_lines: u32) -> RehashProblem {
    RehashProblem::Entry(RehashEntryProblem::PastEndOfFile { entry, file_lines })
}

mod by_range {
    use super::*;

    #[test]
    fn one_stale_entry() {
        let tmp = project(&format!(
            "lib/a.ex:1-2 {OLD} Debug helper\nlib/b.ex:1 {OLD} other\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1-2"]));
        assert_eq!(
            response,
            RehashResponse {
                status: Status::Ok,
                excuse_file: "test-excuses.txt".to_string(),
                rehashed: vec![rehashed(
                    entry(6, "lib/a.ex", (1, 2), A_B, "Debug helper"),
                    OLD
                )],
                unchanged: vec![],
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:1-2       {A_B} Debug helper\n\nlib/b.ex\n:1         {OLD} other\n"
            )
        );
    }

    #[test]
    fn several_ranges_in_the_order_of_the_arguments() {
        let tmp = project(&format!(
            "lib/a.ex:1-2 {OLD} first\nlib/b.ex:1 {OLDER} second\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/b.ex:1", "lib/a.ex:1-2"]));
        assert_eq!(
            response.rehashed,
            vec![
                rehashed(entry(7, "lib/b.ex", (1, 1), A, "second"), OLDER),
                rehashed(entry(6, "lib/a.ex", (1, 2), A_B, "first"), OLD),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:1-2       {A_B} first\n\nlib/b.ex\n:1         {A} second\n"
            )
        );
    }

    #[test]
    fn single_line_written_either_way() {
        let tmp = project(&format!("lib/a.ex:3-3 {OLD} r\nlib/b.ex:1 {OLD} r\n"));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:3", "lib/b.ex:1-1"]));
        assert_eq!(
            response.rehashed,
            vec![
                rehashed(entry(6, "lib/a.ex", (3, 3), A, "r"), OLD),
                rehashed(entry(7, "lib/b.ex", (1, 1), A, "r"), OLD),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:3         {A} r\n\nlib/b.ex\n:1         {A} r\n")
        );
    }

    #[test]
    fn paths_are_compared_once_resolved_and_kept_as_written() {
        let tmp = project(&format!("./lib/x/../a.ex:1-2 {OLD} r\n"));
        let response = run(&options(&tmp.path("proj"), &["lib//a.ex:1-2"]));
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/a.ex", (1, 2), A_B, "r"), OLD)]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\n./lib/x/../a.ex\n:1-2       {A_B} r\n")
        );
    }

    #[test]
    fn absolute_argument() {
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} r\n"));
        let argument = format!("{}:1-2", tmp.path("proj/lib/a.ex"));
        let response = run(&options(&tmp.path("proj"), &[&argument]));
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/a.ex", (1, 2), A_B, "r"), OLD)]
        );
    }

    #[test]
    fn from_a_subdirectory() {
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} r\nlib/b.ex:1 {A} r\n"));
        let response = run(&options(&tmp.path("proj/lib"), &["a.ex:1-2", "b.ex:1"]));
        assert_eq!(
            response,
            RehashResponse {
                status: Status::Ok,
                excuse_file: "../test-excuses.txt".to_string(),
                rehashed: vec![rehashed(entry(6, "a.ex", (1, 2), A_B, "r"), OLD)],
                unchanged: vec![unchanged(7, "b.ex:1")],
            }
        );
    }

    #[test]
    fn quoted_paths_and_special_characters() {
        let tmp = project(&format!(
            "\"lib/my file.ex\":1 {OLD} spaces\n\"lib/a b:c.ex\":1 {OLD} colon\nlib/été.ex:1 {OLD} unicode\n"
        ));
        tmp.file("proj/lib/my file.ex", "a\n");
        tmp.file("proj/lib/a b:c.ex", "a\n");
        tmp.file("proj/lib/été.ex", "a\n");
        let response = run(&options(
            &tmp.path("proj"),
            &["lib/my file.ex:1", "\"lib/a b:c.ex\":1", "lib/été.ex:1"],
        ));
        assert_eq!(
            response.rehashed,
            vec![
                rehashed(
                    EntryRef {
                        line: 6,
                        range: "\"lib/my file.ex\":1".to_string(),
                        path: "lib/my file.ex".to_string(),
                        start: 1,
                        end: 1,
                        hash: A.to_string(),
                        reason: "spaces".to_string(),
                    },
                    OLD
                ),
                rehashed(
                    EntryRef {
                        line: 7,
                        range: "\"lib/a b:c.ex\":1".to_string(),
                        path: "lib/a b:c.ex".to_string(),
                        start: 1,
                        end: 1,
                        hash: A.to_string(),
                        reason: "colon".to_string(),
                    },
                    OLD
                ),
                rehashed(entry(8, "lib/été.ex", (1, 1), A, "unicode"), OLD),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\n\"lib/a b:c.ex\"\n:1         {A} colon\n\n\"lib/my file.ex\"\n:1         {A} spaces\n\nlib/été.ex\n:1         {A} unicode\n"
            )
        );
    }

    #[test]
    fn identical_entries_are_all_rehashed_in_file_order() {
        let tmp = project(&format!(
            "lib/a.ex:1 {OLD} first\nlib/b.ex:1 {OLD} not targeted\n./lib/a.ex:1-1 {OLDER} second\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            response.rehashed,
            vec![
                rehashed(entry(6, "lib/a.ex", (1, 1), A, "first"), OLD),
                rehashed(entry(8, "lib/a.ex", (1, 1), A, "second"), OLDER),
            ]
        );
        assert_eq!(response.unchanged, vec![]);
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\n./lib/a.ex\n:1         {A} second\n\nlib/a.ex\n:1         {A} first\n\nlib/b.ex\n:1         {OLD} not targeted\n"
            )
        );
    }

    #[test]
    fn duplicate_arguments_count_once() {
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} r\nlib/b.ex:1 {A} r\n"));
        let response = run(&options(
            &tmp.path("proj"),
            &[
                "lib/b.ex:1",
                "lib/a.ex:1-2",
                "./lib/a.ex:1-2",
                "lib/b.ex:1-1",
            ],
        ));
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/a.ex", (1, 2), A_B, "r"), OLD)]
        );
        assert_eq!(response.unchanged, vec![unchanged(7, "lib/b.ex:1")]);
    }

    #[test]
    fn only_the_exact_entry_among_overlapping_ones() {
        let tmp = project(&format!(
            "lib/a.ex:1-2 {OLD} wide\nlib/a.ex:1 {OLD} inside\nlib/a.ex:1-3 {OLD} wider\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(7, "lib/a.ex", (1, 1), A, "inside"), OLD)]
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:1         {A} inside\n:1-2       {OLD} wide\n:1-3       {OLD} wider\n"
            )
        );
    }

    #[test]
    fn unquoted_path_with_spaces_and_colons() {
        let tmp = project(&format!("\"lib/a b:c.ex\":1 {OLD} r\n"));
        tmp.file("proj/lib/a b:c.ex", "a\n");
        let response = run(&options(&tmp.path("proj"), &["lib/a b:c.ex:1"]));
        assert_eq!(response.rehashed.len(), 1);
        assert_eq!(response.rehashed[0].entry.path, "lib/a b:c.ex");
    }

    #[test]
    fn exfile_option() {
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} root\n"));
        tmp.file("proj/config/lib/a.ex", "a\nb\n");
        tmp.file(
            "proj/config/custom.txt",
            format!("{FRONTMATTER}./lib/a.ex:1-2 {OLDER} custom\n"),
        );
        let response = run(&RehashOptions {
            exfile: Some("config/custom.txt".to_string()),
            ..options(&tmp.path("proj"), &["config/lib/a.ex:1-2"])
        });
        assert_eq!(
            response,
            RehashResponse {
                status: Status::Ok,
                excuse_file: "config/custom.txt".to_string(),
                rehashed: vec![rehashed(
                    entry(6, "config/lib/a.ex", (1, 2), A_B, "custom"),
                    OLDER
                )],
                unchanged: vec![],
            }
        );
        assert_eq!(
            fs::read_to_string(tmp.path("proj/config/custom.txt")).expect("reading"),
            format!("{FRONTMATTER}\n./lib/a.ex\n:1-2       {A_B} custom\n")
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:1-2 {OLD} root\n")
        );
    }
}

mod hashing {
    use super::*;

    fn rehash_one(content: &[u8], lines: (u32, u32), hash: &str) -> RehashResponse {
        let tmp = project(&format!("{} {hash} r\n", range_text("lib/c.ex", lines)));
        tmp.file("proj/lib/c.ex", content);
        run(&options(
            &tmp.path("proj"),
            &[&range_text("lib/c.ex", lines)],
        ))
    }

    #[test]
    fn up_to_date_entry_is_unchanged() {
        let response = rehash_one(b"a\nb\n", (1, 2), A_B);
        assert_eq!(response.rehashed, vec![]);
        assert_eq!(response.unchanged, vec![unchanged(6, "lib/c.ex:1-2")]);
    }

    #[test]
    fn trailing_whitespace_and_crlf_keep_the_hash() {
        let response = rehash_one(b"a  \r\nb\t\r\n", (1, 2), A_B);
        assert_eq!(response.unchanged, vec![unchanged(6, "lib/c.ex:1-2")]);
    }

    #[test]
    fn byte_order_mark_and_missing_final_newline_keep_the_hash() {
        let response = rehash_one(b"\xEF\xBB\xBFa\nb", (1, 2), A_B);
        assert_eq!(response.unchanged, vec![unchanged(6, "lib/c.ex:1-2")]);
    }

    #[test]
    fn indentation_changes_the_hash() {
        let response = rehash_one(b"  a\n\tb\n", (1, 2), A_B);
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/c.ex", (1, 2), INDENTED, "r"), A_B)]
        );
        assert_eq!(response.unchanged, vec![]);
    }

    #[test]
    fn content_that_is_not_utf8() {
        let response = rehash_one(b"\xFF\xFE\n", (1, 1), OLD);
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/c.ex", (1, 1), NOT_UTF8, "r"), OLD)]
        );
    }

    #[test]
    fn blank_lines_are_rehashed() {
        let response = rehash_one(b"a\n  \t\nb\n", (2, 2), OLD);
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/c.ex", (2, 2), BLANK, "r"), OLD)]
        );
    }

    #[test]
    fn last_line_of_the_file() {
        let response = rehash_one(b"x\ny\na", (3, 3), OLD);
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/c.ex", (3, 3), A, "r"), OLD)]
        );
    }

    #[test]
    fn identical_blocks_elsewhere_in_the_file_do_not_matter() {
        let response = rehash_one(b"a\nb\na\nb\n", (3, 4), OLD);
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/c.ex", (3, 4), A_B, "r"), OLD)]
        );
    }
}

mod coverage {
    use super::*;

    #[test]
    fn covered_lines_are_rehashed() {
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} r\n"));
        tmp.file(
            "proj/cover/lcov.info",
            "SF:lib/a.ex\nDA:1,1\nDA:2,1\nend_of_record\n",
        );
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1-2"]));
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/a.ex", (1, 2), A_B, "r"), OLD)]
        );
    }

    #[test]
    fn no_coverage_report_is_configured() {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "a\n");
        tmp.file(
            "proj/test-excuses.txt",
            format!("+++\nversion = 2\n+++\nlib/a.ex:1 {OLD} r\n"),
        );
        let response = run(&all(&tmp.path("proj")));
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(4, "lib/a.ex", (1, 1), A, "r"), OLD)]
        );
        assert_eq!(
            fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading"),
            format!("+++\nversion = 2\n+++\n\nlib/a.ex\n:1         {A} r\n")
        );
    }

    #[test]
    fn the_report_is_never_read() {
        for frontmatter in [
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/missing.info\"\n+++\n",
            "+++\nversion = 2\nformat = \"lcov\"\n+++\n",
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n",
        ] {
            let tmp = TestDir::new();
            tmp.file("proj/lib/a.ex", "a\n");
            tmp.file("proj/cover/lcov.info", "not a report\n");
            tmp.file(
                "proj/test-excuses.txt",
                format!("{frontmatter}lib/a.ex:1 {OLD} r\n"),
            );
            let response = run(&all(&tmp.path("proj")));
            assert_eq!(response.rehashed.len(), 1, "{frontmatter}");
        }
    }
}

mod writing {
    use super::*;

    #[test]
    fn the_file_is_written_sorted_and_normalized() {
        let tmp = project(&format!(
            "lib/z.ex:1 {OLDER} z\r\n\r\n   lib/a.ex:+01-02\t{OLD}   a  \nlib/b.ex:1 {A} b\n"
        ));
        run(&options(&tmp.path("proj"), &["lib/a.ex:1-2"]));
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:1-2       {A_B} a\n\nlib/b.ex\n:1         {A} b\n\nlib/z.ex\n:1         {OLDER} z\n"
            )
        );
    }

    #[test]
    fn comments_stay_with_their_entry() {
        let tmp = project(&format!(
            "# about z\nlib/z.ex:1 {OLDER} z\n\n# about a\n#   indented note\nlib/a.ex:1-2 {OLD} a\n\n# trailing\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1-2"]));
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(11, "lib/a.ex", (1, 2), A_B, "a"), OLD)]
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n# about a\n#   indented note\n:1-2       {A_B} a\n\nlib/z.ex\n# about z\n:1         {OLDER} z\n\n# trailing\n"
            )
        );
    }

    #[test]
    fn the_frontmatter_is_kept_as_written() {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "a\n");
        tmp.file(
            "proj/test-excuses.txt",
            format!(
                "\u{FEFF}+++\r\n# the configuration\r\nversion = 2   # format\r\nunknown = \"kept\"\r\n+++\r\nlib/a.ex:1 {OLD} r\r\n"
            ),
        );
        run(&all(&tmp.path("proj")));
        assert_eq!(
            fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading"),
            format!(
                "+++\n# the configuration\nversion = 2   # format\nunknown = \"kept\"\n+++\n\nlib/a.ex\n:1         {A} r\n"
            )
        );
    }

    #[test]
    fn nothing_changed_leaves_the_file_untouched() {
        let body = format!("lib/b.ex:1 {A} b\n\n\n  lib/a.ex:1-2 \t{A_B}   a  \n");
        let tmp = project(&body);
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1-2", "lib/b.ex:1"]));
        assert_eq!(response.rehashed, vec![]);
        assert_eq!(
            response.unchanged,
            vec![unchanged(9, "lib/a.ex:1-2"), unchanged(6, "lib/b.ex:1")]
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn nothing_changed_in_a_read_only_file() {
        let body = format!("lib/a.ex:1-2 {A_B} a\n");
        let tmp = project(&body);
        let _locked = Locked::read_only(&tmp.path("proj/test-excuses.txt"));
        let response = run(&all(&tmp.path("proj")));
        assert_eq!(response.unchanged, vec![unchanged(6, "lib/a.ex:1-2")]);
    }

    #[test]
    fn changed_and_unchanged_entries_together() {
        let tmp = project(&format!(
            "lib/b.ex:1 {A} up to date\nlib/a.ex:1-2 {OLD} stale\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/b.ex:1", "lib/a.ex:1-2"]));
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(7, "lib/a.ex", (1, 2), A_B, "stale"), OLD)]
        );
        assert_eq!(response.unchanged, vec![unchanged(6, "lib/b.ex:1")]);
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:1-2       {A_B} stale\n\nlib/b.ex\n:1         {A} up to date\n"
            )
        );
    }
}

mod grouped_entries {
    use super::*;

    #[test]
    fn entries_sharing_a_path() {
        let tmp = project(&format!(
            "\nlib/a.ex\n# why\n:1         {A} sound\n:1-2       {OLD} stale\n"
        ));
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1-2"]));
        assert_eq!(response.rehashed.len(), 1);
        assert_eq!(response.rehashed[0].entry.line, 10);
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n# why\n:1         {A} sound\n:1-2       {A_B} stale\n"
            )
        );
    }

    #[test]
    fn version_1_file_becomes_version_2() {
        let tmp = project("");
        let version_1 = FRONTMATTER.replace("version = 2", "version = 1");
        tmp.file(
            "proj/test-excuses.txt",
            format!("{version_1}lib/a.ex:1-2 {OLD} a\nlib/b.ex:1 {A} b\n"),
        );
        run(&all(&tmp.path("proj")));
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:1-2       {A_B} a\n\nlib/b.ex\n:1         {A} b\n")
        );
    }

    #[test]
    fn version_1_file_is_left_untouched_when_no_hash_changes() {
        let tmp = project("");
        let version_1 = FRONTMATTER.replace("version = 2", "version = 1");
        let text = format!("{version_1}lib/a.ex:1-2 {A_B} a\n");
        tmp.file("proj/test-excuses.txt", &text);
        run(&all(&tmp.path("proj")));
        assert_eq!(excuses(&tmp), text);
    }
}

mod every_entry {
    use super::*;

    #[test]
    fn every_entry_in_file_order() {
        let tmp = project(&format!(
            "lib/b.ex:1 {OLD} b\nlib/a.ex:1-2 {A_B} a\nlib/a.ex:1 {OLDER} overlapping\nlib/a.ex:3 {OLD} three\n"
        ));
        let response = run(&all(&tmp.path("proj")));
        assert_eq!(
            response,
            RehashResponse {
                status: Status::Ok,
                excuse_file: "test-excuses.txt".to_string(),
                rehashed: vec![
                    rehashed(entry(6, "lib/b.ex", (1, 1), A, "b"), OLD),
                    rehashed(entry(8, "lib/a.ex", (1, 1), A, "overlapping"), OLDER),
                    rehashed(entry(9, "lib/a.ex", (3, 3), A, "three"), OLD),
                ],
                unchanged: vec![unchanged(7, "lib/a.ex:1-2")],
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:1         {A} overlapping\n:1-2       {A_B} a\n:3         {A} three\n\nlib/b.ex\n:1         {A} b\n"
            )
        );
    }

    #[test]
    fn from_a_subdirectory() {
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} a\nlib/b.ex:1 {A} b\n"));
        let response = run(&all(&tmp.path("proj/lib")));
        assert_eq!(response.excuse_file, "../test-excuses.txt");
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "a.ex", (1, 2), A_B, "a"), OLD)]
        );
        assert_eq!(response.unchanged, vec![unchanged(7, "b.ex:1")]);
    }

    #[test]
    fn no_entry() {
        for body in ["", "\n\n", "# only a comment\n"] {
            let tmp = project(body);
            let response = run(&all(&tmp.path("proj")));
            assert_eq!(
                response,
                RehashResponse {
                    status: Status::Ok,
                    excuse_file: "test-excuses.txt".to_string(),
                    rehashed: vec![],
                    unchanged: vec![],
                },
                "{body:?}"
            );
            assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"), "{body:?}");
        }
    }

    #[test]
    fn every_entry_up_to_date_leaves_an_unsorted_file_untouched() {
        let body = format!("lib/b.ex:1 {A} b\nlib/a.ex:1-2 {A_B} a\n");
        let tmp = project(&body);
        let response = run(&all(&tmp.path("proj")));
        assert_eq!(response.rehashed, vec![]);
        assert_eq!(
            response.unchanged,
            vec![unchanged(6, "lib/b.ex:1"), unchanged(7, "lib/a.ex:1-2")]
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }
}

mod one_file {
    use super::*;

    #[test]
    fn every_entry_of_the_file() {
        let tmp = project(&format!(
            "lib/a.ex:3 {OLD} three\nlib/b.ex:1 {OLD} other file\n./lib/a.ex:1-2 {OLDER} spelled differently\nlib/a.ex:1 {A} up to date\n"
        ));
        let response = run(&in_file(&tmp.path("proj"), "lib/a.ex"));
        assert_eq!(
            response.rehashed,
            vec![
                rehashed(entry(6, "lib/a.ex", (3, 3), A, "three"), OLD),
                rehashed(
                    entry(8, "lib/a.ex", (1, 2), A_B, "spelled differently"),
                    OLDER
                ),
            ]
        );
        assert_eq!(response.unchanged, vec![unchanged(9, "lib/a.ex:1")]);
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\n./lib/a.ex\n:1-2       {A_B} spelled differently\n\nlib/a.ex\n:1         {A} up to date\n:3         {A} three\n\nlib/b.ex\n:1         {OLD} other file\n"
            )
        );
    }

    #[test]
    fn path_relative_to_the_current_directory() {
        for path in ["a.ex", "./x/../a.ex", "../lib/a.ex"] {
            let tmp = project(&format!("lib/a.ex:1-2 {OLD} a\nlib/b.ex:1 {OLD} b\n"));
            let response = run(&in_file(&tmp.path("proj/lib"), path));
            assert_eq!(
                response.rehashed,
                vec![rehashed(entry(6, "a.ex", (1, 2), A_B, "a"), OLD)],
                "{path}"
            );
            assert_eq!(
                excuses(&tmp),
                format!(
                    "{FRONTMATTER}\nlib/a.ex\n:1-2       {A_B} a\n\nlib/b.ex\n:1         {OLD} b\n"
                ),
                "{path}"
            );
        }
    }

    #[test]
    fn absolute_path() {
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} a\n"));
        let response = run(&in_file(&tmp.path("proj"), &tmp.path("proj/lib/a.ex")));
        assert_eq!(response.rehashed.len(), 1);
    }

    #[test]
    fn path_with_spaces_and_special_characters_is_taken_verbatim() {
        let tmp = project(&format!(
            "\"lib/my file:1.ex\":1 {OLD} r\nlib/a.ex:1 {OLD} r\n"
        ));
        tmp.file("proj/lib/my file:1.ex", "a\n");
        let response = run(&in_file(&tmp.path("proj"), "lib/my file:1.ex"));
        assert_eq!(response.rehashed.len(), 1);
        assert_eq!(response.rehashed[0].entry.path, "lib/my file:1.ex");
    }

    #[test]
    fn no_entry_for_the_path() {
        let body = format!("lib/b.ex:1 {OLD} b\nlib/a.ex:1-2 {OLD} a\n");
        let tmp = project(&body);
        for path in [
            "lib/nope.ex",
            "lib/a.ex:1-2",
            "lib",
            "lib/",
            "lib/a",
            "",
            ".",
            "\"lib/a.ex\"",
        ] {
            let response = run(&in_file(&tmp.path("proj"), path));
            assert_eq!(
                response,
                RehashResponse {
                    status: Status::Ok,
                    excuse_file: "test-excuses.txt".to_string(),
                    rehashed: vec![],
                    unchanged: vec![],
                },
                "{path:?}"
            );
        }
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn file_that_does_not_exist_and_has_no_entry() {
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} a\n"));
        let response = run(&in_file(&tmp.path("proj"), "lib/gone.ex"));
        assert_eq!(response.rehashed, vec![]);
    }
}

mod problems {
    use super::*;

    fn abs(tmp: &TestDir, relative: &str) -> String {
        tmp.path(&format!("proj/{relative}"))
    }

    #[test]
    fn ranges_not_found() {
        let body = format!("lib/a.ex:1-2 {OLD} a\nlib/a.ex:3 {OLD} three\n");
        let tmp = project(&body);
        let (path, problems) = refused(&options(
            &tmp.path("proj"),
            &["lib/a.ex:5", "lib/a.ex:2-3", "lib/a.ex:1-2", "lib/b.ex:1"],
        ));
        assert_eq!(path, abs(&tmp, "test-excuses.txt"));
        let a = abs(&tmp, "lib/a.ex");
        assert_eq!(
            problems,
            vec![
                not_found(&a, (5, 5)),
                overlap(
                    &a,
                    (2, 3),
                    &[(6, &format!("{a}:1-2")), (7, &format!("{a}:3"))]
                ),
                not_found(&abs(&tmp, "lib/b.ex"), (1, 1)),
            ]
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn empty_excuse_file() {
        let tmp = project("");
        let (_, problems) = refused(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert_eq!(problems, vec![not_found(&abs(&tmp, "lib/a.ex"), (1, 1))]);
    }

    #[test]
    fn files_that_are_missing() {
        let tmp = project(&format!(
            "lib/gone.ex:1 {OLD} gone\nlib/broken.ex:1 {OLD} broken link\nlib/a.ex/b.ex:1 {OLD} through a file\n"
        ));
        symlink(
            tmp.path("proj/lib/nowhere.ex"),
            tmp.path("proj/lib/broken.ex"),
        )
        .expect("creating a symlink");
        let (_, problems) = refused(&all(&tmp.path("proj")));
        assert_eq!(
            problems,
            vec![
                missing_file(entry(6, &abs(&tmp, "lib/gone.ex"), (1, 1), OLD, "gone")),
                missing_file(entry(
                    7,
                    &abs(&tmp, "lib/broken.ex"),
                    (1, 1),
                    OLD,
                    "broken link"
                )),
                missing_file(entry(
                    8,
                    &abs(&tmp, "lib/a.ex/b.ex"),
                    (1, 1),
                    OLD,
                    "through a file"
                )),
            ]
        );
    }

    #[test]
    fn paths_that_are_not_files() {
        let tmp = project(&format!(
            "lib/dir:1 {OLD} directory\nlib/a.ex/:1 {OLD} trailing slash\nlib/link:1 {OLD} link to a directory\n"
        ));
        tmp.dir("proj/lib/dir");
        symlink(tmp.path("proj/lib/dir"), tmp.path("proj/lib/link")).expect("creating a symlink");
        let (_, problems) = refused(&all(&tmp.path("proj")));
        assert_eq!(
            problems,
            vec![
                not_a_file(entry(6, &abs(&tmp, "lib/dir"), (1, 1), OLD, "directory")),
                not_a_file(entry(
                    7,
                    &abs(&tmp, "lib/a.ex/"),
                    (1, 1),
                    OLD,
                    "trailing slash"
                )),
                not_a_file(entry(
                    8,
                    &abs(&tmp, "lib/link"),
                    (1, 1),
                    OLD,
                    "link to a directory"
                )),
            ]
        );
    }

    #[test]
    fn symlink_to_a_file_is_followed() {
        let tmp = project(&format!("lib/link.ex:1-2 {OLD} r\n"));
        symlink(tmp.path("proj/lib/a.ex"), tmp.path("proj/lib/link.ex"))
            .expect("creating a symlink");
        let response = run(&all(&tmp.path("proj")));
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/link.ex", (1, 2), A_B, "r"), OLD)]
        );
    }

    #[test]
    fn past_the_end_of_the_file() {
        let tmp = project(&format!(
            "lib/a.ex:2-9 {OLD} longer\nlib/a.ex:4 {OLD} next line\nlib/empty.ex:1 {OLD} empty\nlib/short.ex:2 {OLD} no final newline\n"
        ));
        tmp.file("proj/lib/empty.ex", "");
        tmp.file("proj/lib/short.ex", "a");
        let (_, problems) = refused(&all(&tmp.path("proj")));
        assert_eq!(
            problems,
            vec![
                past_end_of_file(entry(6, &abs(&tmp, "lib/a.ex"), (2, 9), OLD, "longer"), 3),
                past_end_of_file(
                    entry(7, &abs(&tmp, "lib/a.ex"), (4, 4), OLD, "next line"),
                    3
                ),
                past_end_of_file(
                    entry(8, &abs(&tmp, "lib/empty.ex"), (1, 1), OLD, "empty"),
                    0
                ),
                past_end_of_file(
                    entry(
                        9,
                        &abs(&tmp, "lib/short.ex"),
                        (2, 2),
                        OLD,
                        "no final newline"
                    ),
                    1
                ),
            ]
        );
    }

    #[test]
    fn outside_the_directory_of_the_excuse_file() {
        let tmp = project(&format!(
            "../other/a.ex:1 {OLD} sibling\n/elsewhere/b.ex:1 {OLD} absolute\n.:1 {OLD} the directory itself\n"
        ));
        let other = tmp.file("other/a.ex", "a\n");
        let _locked = Locked::new(&other);
        let (_, problems) = refused(&options(
            &tmp.path("proj"),
            &["../other/a.ex:1", "/elsewhere/b.ex:1", ".:1"],
        ));
        assert_eq!(
            problems,
            vec![
                outside_root(entry(6, &other, (1, 1), OLD, "sibling")),
                outside_root(entry(7, "/elsewhere/b.ex", (1, 1), OLD, "absolute")),
                outside_root(entry(
                    8,
                    &tmp.path("proj"),
                    (1, 1),
                    OLD,
                    "the directory itself"
                )),
            ]
        );
    }

    #[test]
    fn outside_the_directory_with_the_in_option() {
        let tmp = project(&format!("../other/a.ex:1 {OLD} sibling\n"));
        let other = tmp.file("other/a.ex", "a\n");
        let (_, problems) = refused(&in_file(&tmp.path("proj"), "../other/a.ex"));
        assert_eq!(
            problems,
            vec![outside_root(entry(6, &other, (1, 1), OLD, "sibling"))]
        );
    }

    #[test]
    fn every_problem_in_file_order_with_all() {
        let body = format!(
            "lib/gone.ex:1 {OLD} gone\nlib/a.ex:1-2 {OLD} fine\n../out.ex:1 {OLD} out\nlib/a.ex:7 {A} past\nlib/b.ex:1 {A} up to date\n"
        );
        let tmp = project(&body);
        let (_, problems) = refused(&all(&tmp.path("proj")));
        assert_eq!(
            problems,
            vec![
                missing_file(entry(6, &abs(&tmp, "lib/gone.ex"), (1, 1), OLD, "gone")),
                outside_root(entry(8, &tmp.path("out.ex"), (1, 1), OLD, "out")),
                past_end_of_file(entry(9, &abs(&tmp, "lib/a.ex"), (7, 7), A, "past"), 3),
            ]
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn problems_in_the_order_of_the_arguments() {
        let body = format!(
            "lib/gone.ex:1 {OLD} first gone\nlib/a.ex:1-2 {OLD} fine\n./lib/gone.ex:1 {OLDER} second gone\nlib/a.ex:9 {OLD} past\n"
        );
        let tmp = project(&body);
        let (_, problems) = refused(&options(
            &tmp.path("proj"),
            &["lib/a.ex:9", "lib/b.ex:1", "lib/gone.ex:1", "lib/a.ex:1-2"],
        ));
        let gone = abs(&tmp, "lib/gone.ex");
        assert_eq!(
            problems,
            vec![
                past_end_of_file(entry(9, &abs(&tmp, "lib/a.ex"), (9, 9), OLD, "past"), 3),
                not_found(&abs(&tmp, "lib/b.ex"), (1, 1)),
                missing_file(entry(6, &gone, (1, 1), OLD, "first gone")),
                missing_file(entry(8, &gone, (1, 1), OLDER, "second gone")),
            ]
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn quoted_path_in_a_problem() {
        let tmp = project(&format!("\"lib/my file.ex\":1 {OLD} r\n"));
        let (_, problems) = refused(&options(&tmp.path("proj"), &["lib/my file.ex:1"]));
        let path = abs(&tmp, "lib/my file.ex");
        assert_eq!(
            problems,
            vec![missing_file(EntryRef {
                line: 6,
                range: format!("\"{path}\":1"),
                path,
                start: 1,
                end: 1,
                hash: OLD.to_string(),
                reason: "r".to_string(),
            })]
        );
    }

    #[test]
    fn entries_that_are_not_targeted_are_not_checked() {
        let body = format!(
            "lib/a.ex:1-2 {OLD} a\nlib/gone.ex:1 {OLD} gone\nlib/b.ex:9 {OLD} past\n../out.ex:1 {OLD} out\n"
        );
        let tmp = project(&body);
        let response = run(&options(&tmp.path("proj"), &["lib/a.ex:1-2"]));
        assert_eq!(response.rehashed.len(), 1);
        let tmp = project(&body);
        let response = run(&in_file(&tmp.path("proj"), "lib/a.ex"));
        assert_eq!(
            response.rehashed,
            vec![rehashed(entry(6, "lib/a.ex", (1, 2), A_B, "a"), OLD)]
        );
    }

    #[test]
    fn unreadable_source_file() {
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} a\nlib/b.ex:1 {OLD} b\n"));
        let source = tmp.path("proj/lib/b.ex");
        let _locked = Locked::new(&source);
        match error(&all(&tmp.path("proj"))) {
            Error::Source(crate::entry_checks::EntryCheckError::Unreadable { path, .. }) => {
                assert_eq!(path, source)
            }
            other => panic!("expected an unreadable source, got {other:?}"),
        }
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:1-2 {OLD} a\nlib/b.ex:1 {OLD} b\n")
        );
    }

    #[test]
    fn unreadable_source_file_that_is_not_targeted() {
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} a\nlib/b.ex:1 {OLD} b\n"));
        let _locked = Locked::new(&tmp.path("proj/lib/b.ex"));
        let response = run(&in_file(&tmp.path("proj"), "lib/a.ex"));
        assert_eq!(response.rehashed.len(), 1);
    }
}

mod arguments {
    use super::*;

    #[test]
    fn invalid_range() {
        let tmp = project(&format!("lib/a.ex:1 {OLD} r\n"));
        let cwd = tmp.path("proj");
        assert_eq!(
            invalid_arguments(&options(&cwd, &["lib/a.ex:0"])),
            "invalid range `lib/a.ex:0`: invalid line number"
        );
        assert_eq!(
            invalid_arguments(&options(
                &cwd,
                &["lib/a.ex:1", "lib/a.ex:5-2", "lib/a.ex:0"]
            )),
            "invalid range `lib/a.ex:5-2`: the end is before the start"
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}lib/a.ex:1 {OLD} r\n"));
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
}

mod errors {
    use super::*;

    #[test]
    fn no_excuse_file() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("empty");
        for options in [
            options(&cwd, &["lib/a.ex:1"]),
            all(&cwd),
            in_file(&cwd, "a.ex"),
        ] {
            match error(&options) {
                Error::Discovery(DiscoveryError::NotFound { start }) => assert_eq!(start, cwd),
                other => panic!("expected the excuse file not found, got {other:?}"),
            }
        }
    }

    #[test]
    fn missing_exfile_option_target() {
        let tmp = project("");
        let err = error(&RehashOptions {
            exfile: Some("nope.txt".to_string()),
            ..all(&tmp.path("proj"))
        });
        assert_eq!(err.code(), "excuse_file_missing");
    }

    #[test]
    fn invalid_excuse_file() {
        let tmp = project("lib/a.ex:1 nothash r\n");
        let err = error(&all(&tmp.path("proj")));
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
        let tmp = project(&format!("lib/a.ex:1-2 {OLD} r\n"));
        let _locked = Locked::read_only(&tmp.path("proj/test-excuses.txt"));
        let err = error(&options(&tmp.path("proj"), &["lib/a.ex:1-2", "lib/b.ex:1"]));
        assert_eq!(err.code(), "rehash_refused");
    }

    #[test]
    fn unwritable_excuse_file() {
        let body = format!("lib/a.ex:1-2 {OLD} r\n");
        let tmp = project(&body);
        let path = tmp.path("proj/test-excuses.txt");
        let locked = Locked::read_only(&path);
        match error(&all(&tmp.path("proj"))) {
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

    fn project_with_unknown_keys(body: &str) -> TestDir {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "a\n");
        tmp.file(
            "proj/test-excuses.txt",
            format!("+++\nversion = 2\ncolour = true\nshape = 1\n+++\n{body}"),
        );
        tmp
    }

    #[test]
    fn unknown_frontmatter_keys() {
        let tmp = project_with_unknown_keys(&format!("lib/a.ex:1 {OLD} r\n"));
        let (result, warnings) = run_with(&all(&tmp.path("proj")));
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(warnings, vec![unknown("colour"), unknown("shape")]);
    }

    #[test]
    fn warnings_come_before_a_refusal() {
        let tmp = project_with_unknown_keys("");
        let (result, warnings) = run_with(&options(&tmp.path("proj"), &["lib/a.ex:1"]));
        assert!(
            matches!(result, Err(Error::RehashRefused { .. })),
            "{result:?}"
        );
        assert_eq!(warnings, vec![unknown("colour"), unknown("shape")]);
    }

    #[test]
    fn no_warning_without_unknown_keys() {
        let tmp = project(&format!("lib/a.ex:1 {OLD} r\n"));
        let (_, warnings) = run_with(&all(&tmp.path("proj")));
        assert_eq!(warnings, vec![]);
    }
}

mod json {
    use super::*;
    use serde_json::{Value, json};

    fn encoded<T: serde::Serialize>(value: &T) -> Value {
        serde_json::to_value(value).expect("encoding")
    }

    fn response() -> RehashResponse {
        RehashResponse {
            status: Status::Ok,
            excuse_file: "test-excuses.txt".to_string(),
            rehashed: vec![rehashed(
                entry(6, "lib/a.ex", (2, 3), INDENTED, "Debug helper"),
                A_B,
            )],
            unchanged: vec![unchanged(7, "lib/a.ex:5")],
        }
    }

    #[test]
    fn response_from_the_spec() {
        assert_eq!(
            encoded(&response()),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "rehashed": [
                    {"line": 6, "range": "lib/a.ex:2-3", "path": "lib/a.ex", "start": 2,
                     "end": 3, "hash": INDENTED, "reason": "Debug helper",
                     "previous_hash": A_B},
                ],
                "unchanged": [{"line": 7, "range": "lib/a.ex:5"}],
            })
        );
    }

    #[test]
    fn keys_are_written_in_a_fixed_order() {
        assert_eq!(
            serde_json::to_string(&response()).expect("encoding"),
            "{\"status\":\"ok\",\"excuse_file\":\"test-excuses.txt\",\
             \"rehashed\":[{\"line\":6,\"range\":\"lib/a.ex:2-3\",\"path\":\"lib/a.ex\",\"start\":2,\"end\":3,\
             \"hash\":\"4dc1c286ea52\",\"reason\":\"Debug helper\",\"previous_hash\":\"c60f8ba575c1\"}],\
             \"unchanged\":[{\"line\":7,\"range\":\"lib/a.ex:5\"}]}"
        );
    }

    #[test]
    fn empty_lists_are_written() {
        let response = RehashResponse {
            rehashed: vec![],
            unchanged: vec![],
            ..response()
        };
        assert_eq!(
            serde_json::to_string(&response).expect("encoding"),
            "{\"status\":\"ok\",\"excuse_file\":\"test-excuses.txt\",\"rehashed\":[],\"unchanged\":[]}"
        );
    }

    #[test]
    fn refusal_from_the_spec() {
        let error = Error::RehashRefused {
            path: "/proj/test-excuses.txt".to_string(),
            problems: vec![
                not_found("/proj/lib/b.ex", (7, 7)),
                past_end_of_file(entry(6, "/proj/lib/a.ex", (2, 9), A_B, "Debug helper"), 4),
            ],
        };
        assert_eq!(
            serde_json::to_string(&error).expect("encoding"),
            "{\"code\":\"rehash_refused\",\
             \"message\":\"cannot rehash entries of the excuse file /proj/test-excuses.txt: the request has 2 problems\",\
             \"details\":{\"path\":\"/proj/test-excuses.txt\",\"problems\":[\
             {\"kind\":\"not_found\",\"range\":\"/proj/lib/b.ex:7\",\"path\":\"/proj/lib/b.ex\",\"start\":7,\"end\":7},\
             {\"kind\":\"past_end_of_file\",\"entry\":{\"line\":6,\"range\":\"/proj/lib/a.ex:2-9\",\
             \"path\":\"/proj/lib/a.ex\",\"start\":2,\"end\":9,\"hash\":\"c60f8ba575c1\",\
             \"reason\":\"Debug helper\"},\"file_lines\":4}]}}"
        );
    }

    #[test]
    fn every_kind_of_problem() {
        let error = Error::RehashRefused {
            path: "/proj/test-excuses.txt".to_string(),
            problems: vec![
                overlap("/proj/lib/a.ex", (2, 2), &[(6, "/proj/lib/a.ex:2-3")]),
                outside_root(entry(7, "/other/a.ex", (1, 1), OLD, "r")),
                not_a_file(entry(8, "/proj/lib", (1, 1), OLD, "r")),
                missing_file(entry(9, "/proj/gone.ex", (3, 4), OLD, "r")),
            ],
        };
        let entry_json = |line: u32, path: &str, range: &str, start: u32, end: u32| {
            json!({"line": line, "range": range, "path": path, "start": start, "end": end,
                   "hash": OLD, "reason": "r"})
        };
        assert_eq!(
            encoded(&error),
            json!({
                "code": "rehash_refused",
                "message": "cannot rehash entries of the excuse file /proj/test-excuses.txt: the request has 4 problems",
                "details": {
                    "path": "/proj/test-excuses.txt",
                    "problems": [
                        {"kind": "overlap", "range": "/proj/lib/a.ex:2", "path": "/proj/lib/a.ex",
                         "start": 2, "end": 2,
                         "entries": [{"line": 6, "range": "/proj/lib/a.ex:2-3"}]},
                        {"kind": "outside_root",
                         "entry": entry_json(7, "/other/a.ex", "/other/a.ex:1", 1, 1)},
                        {"kind": "not_a_file",
                         "entry": entry_json(8, "/proj/lib", "/proj/lib:1", 1, 1)},
                        {"kind": "missing_file",
                         "entry": entry_json(9, "/proj/gone.ex", "/proj/gone.ex:3-4", 3, 4)},
                    ],
                },
            })
        );
    }

    #[test]
    fn a_single_problem() {
        let error = Error::RehashRefused {
            path: "/proj/test-excuses.txt".to_string(),
            problems: vec![not_found("/proj/lib/b.ex", (7, 7))],
        };
        assert_eq!(
            error.to_string(),
            "cannot rehash entries of the excuse file /proj/test-excuses.txt: the request has 1 problem"
        );
        assert_eq!(error.code(), "rehash_refused");
    }
}
