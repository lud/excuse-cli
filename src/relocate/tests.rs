use super::*;
use crate::excuse_hasher;
use crate::paths::DiscoveryError;
use crate::test_support::{Locked, TestDir, committed_repo, git};
use std::fs;
use std::os::unix::fs::symlink;

// The frontmatter of the test projects takes the first five lines of the excuse
// file, so its first body line is line 6. The report it configures does not
// exist: `relocate` never reads it.
const FRONTMATTER: &str =
    "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

// A hash that matches no code of the test projects.
const GONE: &str = "000000000000";

// The hash of a block, computed by the hasher, whose rules the search follows.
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

fn options(cwd: &str) -> RelocateOptions {
    RelocateOptions {
        cwd: cwd.to_string(),
        exfile: None,
        git_baseline: None,
    }
}

fn run_with(options: &RelocateOptions) -> (Result<RelocateResponse, Error>, Vec<Warning>) {
    let mut warnings = Vec::new();
    let result = relocate(options, &mut |warning| warnings.push(warning));
    (result, warnings)
}

fn run(options: &RelocateOptions) -> RelocateResponse {
    match run_with(options).0 {
        Ok(response) => response,
        Err(err) => panic!("relocate failed: {err:?}"),
    }
}

fn run_in(tmp: &TestDir) -> RelocateResponse {
    run(&options(&tmp.path("proj")))
}

fn error(options: &RelocateOptions) -> Error {
    match run_with(options).0 {
        Err(err) => err,
        Ok(response) => panic!("expected an error, got {response:?}"),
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

fn moved(entry: EntryRef, previous_range: &str) -> MovedEntry {
    MovedEntry {
        entry,
        previous_range: previous_range.to_string(),
    }
}

fn at(path: &str, lines: (u32, u32)) -> MatchRange {
    MatchRange {
        range: range_text(path, lines),
        path: path.to_string(),
        start: lines.0,
        end: lines.1,
    }
}

fn other(line: u32, range: &str) -> OtherEntry {
    OtherEntry {
        line,
        range: range.to_string(),
    }
}

fn no_match(entry: EntryRef) -> Unresolved {
    Unresolved::NoMatch { entry }
}

fn several(entry: EntryRef, matches: Vec<MatchRange>, match_count: u32) -> Unresolved {
    Unresolved::SeveralMatches {
        entry,
        matches,
        match_count,
    }
}

fn overlap(entry: EntryRef, target: MatchRange, entries: Vec<OtherEntry>) -> Unresolved {
    Unresolved::Overlap {
        entry,
        target,
        entries,
    }
}

fn repeated(entry: EntryRef, target: MatchRange, entries: Vec<OtherEntry>) -> Unresolved {
    Unresolved::RepeatedMatch {
        entry,
        target,
        entries,
    }
}

mod moving {
    use super::*;

    #[test]
    fn a_block_that_moved_down() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} Debug helper\n"));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(
            response,
            RelocateResponse {
                status: Status::Ok,
                excuse_file: "test-excuses.txt".to_string(),
                moved: vec![moved(
                    entry(6, "lib/a.ex", (3, 4), &ab, "Debug helper"),
                    "lib/a.ex:1-2"
                )],
                unresolved: vec![],
                max_entry_problems_shown: 5,
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:3-4       {ab} Debug helper\n")
        );
    }

    #[test]
    fn a_block_that_moved_up() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:5-6 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "a\nb\nx\ny\nz\nw\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (1, 2), &ab, "r"),
                "lib/a.ex:5-6"
            )]
        );
    }

    #[test]
    fn a_single_line() {
        let tmp = project(&format!("lib/a.ex:1 {} r\n", h("a")));
        tmp.file("proj/lib/a.ex", "x\na\ny\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (2, 2), &h("a"), "r"),
                "lib/a.ex:1"
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2         {} r\n", h("a"))
        );
    }

    #[test]
    fn past_the_end_of_a_file_that_shrank() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:8-9 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (2, 3), &ab, "r"),
                "lib/a.ex:8-9"
            )]
        );
    }

    #[test]
    fn last_lines_of_a_file_without_a_final_newline() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (3, 4), &ab, "r"),
                "lib/a.ex:1-2"
            )]
        );
    }

    #[test]
    fn a_target_overlapping_the_entry_itself() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:2-3 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "x\nz\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (3, 4), &ab, "r"),
                "lib/a.ex:2-3"
            )]
        );
    }

    #[test]
    fn the_whole_file() {
        let block = h("a\nb\nc");
        let tmp = project(&format!("lib/a.ex:2-4 {block} r\n"));
        tmp.file("proj/lib/a.ex", "a\nb\nc\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (1, 3), &block, "r"),
                "lib/a.ex:2-4"
            )]
        );
    }

    #[test]
    fn several_entries_in_file_order() {
        let ab = h("a\nb");
        let c = h("c");
        let tmp = project(&format!(
            "lib/b.ex:1 {c} in b\nlib/a.ex:1-2 {ab} in a\nlib/a.ex:3 {c} also in a\n"
        ));
        tmp.file("proj/lib/a.ex", "x\nc\na\nb\n");
        tmp.file("proj/lib/b.ex", "y\nc\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![
                moved(entry(6, "lib/b.ex", (2, 2), &c, "in b"), "lib/b.ex:1"),
                moved(entry(7, "lib/a.ex", (3, 4), &ab, "in a"), "lib/a.ex:1-2"),
                moved(entry(8, "lib/a.ex", (2, 2), &c, "also in a"), "lib/a.ex:3"),
            ]
        );
        assert_eq!(response.status, Status::Ok);
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:2         {c} also in a\n:3-4       {ab} in a\n\nlib/b.ex\n:2         {c} in b\n"
            )
        );
    }

    #[test]
    fn the_same_block_in_two_files() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} a\nlib/b.ex:1-2 {ab} b\n"));
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        tmp.file("proj/lib/b.ex", "y\ny\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![
                moved(entry(6, "lib/a.ex", (2, 3), &ab, "a"), "lib/a.ex:1-2"),
                moved(entry(7, "lib/b.ex", (3, 4), &ab, "b"), "lib/b.ex:1-2"),
            ]
        );
    }

    #[test]
    fn two_entries_swap_places() {
        let ab = h("a\nb");
        let cd = h("c\nd");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} ab\nlib/a.ex:3-4 {cd} cd\n"));
        tmp.file("proj/lib/a.ex", "c\nd\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![
                moved(entry(6, "lib/a.ex", (3, 4), &ab, "ab"), "lib/a.ex:1-2"),
                moved(entry(7, "lib/a.ex", (1, 2), &cd, "cd"), "lib/a.ex:3-4"),
            ]
        );
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:1-2       {cd} cd\n:3-4       {ab} ab\n")
        );
    }

    #[test]
    fn an_entry_moves_where_another_one_leaves() {
        let ab = h("a\nb");
        let cd = h("c\nd");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} ab\nlib/a.ex:3-4 {cd} cd\n"));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\nc\nd\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![
                moved(entry(6, "lib/a.ex", (3, 4), &ab, "ab"), "lib/a.ex:1-2"),
                moved(entry(7, "lib/a.ex", (5, 6), &cd, "cd"), "lib/a.ex:3-4"),
            ]
        );
    }

    #[test]
    fn an_entry_moves_next_to_another_one() {
        let ab = h("a\nb");
        let c = h("c");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} moves\nlib/a.ex:5 {c} stays\n"));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\nc\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (3, 4), &ab, "moves"),
                "lib/a.ex:1-2"
            )]
        );
        assert_eq!(response.unresolved, vec![]);
    }

    #[test]
    fn hashing_rules_of_the_hasher() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "\u{FEFF}x\r\na  \r\nb\t\r\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (2, 3), &ab, "r"),
                "lib/a.ex:1-2"
            )]
        );
    }

    #[test]
    fn content_that_is_not_utf8() {
        let not_utf8 = "56e8c7c3d388"; // the bytes FF FE, from the hasher tests
        let tmp = project(&format!("lib/a.ex:1 {not_utf8} r\n"));
        tmp.file("proj/lib/a.ex", b"x\n\xFF\xFE\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (2, 2), not_utf8, "r"),
                "lib/a.ex:1"
            )]
        );
    }

    #[test]
    fn the_path_is_kept_as_written() {
        let ab = h("a\nb");
        let tmp = project(&format!("./lib/x/../a.ex:1-2 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (2, 3), &ab, "r"),
                "lib/a.ex:1-2"
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\n./lib/x/../a.ex\n:2-3       {ab} r\n")
        );
    }

    #[test]
    fn quoted_paths_and_special_characters() {
        let a = h("a");
        let tmp = project(&format!(
            "\"lib/my file.ex\":1 {a} spaces\n\"lib/a b:c.ex\":1 {a} colon\nlib/été.ex:1 {a} unicode\n"
        ));
        for path in ["lib/my file.ex", "lib/a b:c.ex", "lib/été.ex"] {
            tmp.file(&format!("proj/{path}"), "x\na\n");
        }
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![
                moved(
                    EntryRef {
                        range: "\"lib/my file.ex\":2".to_string(),
                        ..entry(6, "lib/my file.ex", (2, 2), &a, "spaces")
                    },
                    "\"lib/my file.ex\":1"
                ),
                moved(
                    EntryRef {
                        range: "\"lib/a b:c.ex\":2".to_string(),
                        ..entry(7, "lib/a b:c.ex", (2, 2), &a, "colon")
                    },
                    "\"lib/a b:c.ex\":1"
                ),
                moved(
                    entry(8, "lib/été.ex", (2, 2), &a, "unicode"),
                    "lib/été.ex:1"
                ),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\n\"lib/a b:c.ex\"\n:2         {a} colon\n\n\"lib/my file.ex\"\n:2         {a} spaces\n\nlib/été.ex\n:2         {a} unicode\n"
            )
        );
    }

    #[test]
    fn symlink_to_a_file_is_followed() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/link.ex:1-2 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        symlink(tmp.path("proj/lib/a.ex"), tmp.path("proj/lib/link.ex"))
            .expect("creating a symlink");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/link.ex", (2, 3), &ab, "r"),
                "lib/link.ex:1-2"
            )]
        );
    }

    #[test]
    fn from_a_subdirectory() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        let response = run(&options(&tmp.path("proj/lib")));
        assert_eq!(response.excuse_file, "../test-excuses.txt");
        assert_eq!(
            response.moved,
            vec![moved(entry(6, "a.ex", (2, 3), &ab, "r"), "a.ex:1-2")]
        );
    }

    #[test]
    fn exfile_option() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} root\n"));
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        tmp.file("proj/config/a.ex", "x\ny\na\nb\n");
        tmp.file(
            "proj/config/custom.txt",
            format!("{FRONTMATTER}a.ex:1-2 {ab} custom\n"),
        );
        let response = run(&RelocateOptions {
            exfile: Some("config/custom.txt".to_string()),
            ..options(&tmp.path("proj"))
        });
        assert_eq!(response.excuse_file, "config/custom.txt");
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "config/a.ex", (3, 4), &ab, "custom"),
                "config/a.ex:1-2"
            )]
        );
        assert_eq!(
            fs::read_to_string(tmp.path("proj/config/custom.txt")).expect("reading"),
            format!("{FRONTMATTER}\na.ex\n:3-4       {ab} custom\n")
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:1-2 {ab} root\n")
        );
    }
}

mod left_alone {
    use super::*;

    #[test]
    fn sound_entries_are_not_listed() {
        let ab = h("a\nb");
        let body = format!("lib/b.ex:1 {} b\nlib/a.ex:1-2 {ab} a\n", h("y"));
        let tmp = project(&body);
        tmp.file("proj/lib/a.ex", "a\nb\nx\na\nb\n");
        tmp.file("proj/lib/b.ex", "y\n");
        let response = run_in(&tmp);
        assert_eq!(
            response,
            RelocateResponse {
                status: Status::Ok,
                excuse_file: "test-excuses.txt".to_string(),
                moved: vec![],
                unresolved: vec![],
                max_entry_problems_shown: 5,
            }
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn no_entry() {
        for body in ["", "\n", "# only a comment\n"] {
            let tmp = project(body);
            let response = run_in(&tmp);
            assert_eq!(response.moved, vec![], "{body:?}");
            assert_eq!(response.unresolved, vec![], "{body:?}");
            assert_eq!(response.status, Status::Ok, "{body:?}");
            assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"), "{body:?}");
        }
    }

    #[test]
    fn entries_whose_file_cannot_be_searched() {
        let ab = h("a\nb");
        let body = format!(
            "lib/gone.ex:1-2 {ab} missing\nlib/dir:1-2 {ab} directory\nlib/a.ex/:1-2 {ab} trailing slash\n../other/a.ex:1-2 {ab} outside\n.:1-2 {ab} the directory itself\n"
        );
        let tmp = project(&body);
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        tmp.dir("proj/lib/dir");
        let outside = tmp.file("other/a.ex", "x\na\nb\n");
        let _locked = Locked::new(&outside);
        let response = run_in(&tmp);
        assert_eq!(response.moved, vec![]);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(response.status, Status::Ok);
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn the_coverage_report_is_never_read() {
        let ab = h("a\nb");
        for frontmatter in [
            "+++\nversion = 2\n+++\n",
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/missing.info\"\n+++\n",
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n",
        ] {
            let tmp = TestDir::new();
            tmp.file("proj/lib/a.ex", "x\na\nb\n");
            tmp.file("proj/cover/lcov.info", "not a report\n");
            tmp.file(
                "proj/test-excuses.txt",
                format!("{frontmatter}lib/a.ex:1-2 {ab} r\n"),
            );
            let response = run_in(&tmp);
            assert_eq!(response.moved.len(), 1, "{frontmatter}");
        }
    }

    #[test]
    fn covered_lines_do_not_matter() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        tmp.file(
            "proj/cover/lcov.info",
            "SF:lib/a.ex\nDA:1,1\nDA:2,1\nDA:3,1\nend_of_record\n",
        );
        let response = run_in(&tmp);
        assert_eq!(response.moved.len(), 1);
    }

    #[test]
    fn nothing_moved_leaves_an_unsorted_file_untouched() {
        let ab = h("a\nb");
        let body = format!("lib/b.ex:1 {GONE} gone\n\n   lib/a.ex:1-2\t{ab}   sound  \n");
        let tmp = project(&body);
        tmp.file("proj/lib/a.ex", "a\nb\n");
        tmp.file("proj/lib/b.ex", "y\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved, vec![]);
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn nothing_moved_in_a_read_only_file() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "a\nb\n");
        let _locked = Locked::read_only(&tmp.path("proj/test-excuses.txt"));
        let response = run_in(&tmp);
        assert_eq!(response.moved, vec![]);
    }
}

mod unresolved {
    use super::*;

    #[test]
    fn a_block_that_is_gone() {
        let tmp = project(&format!("lib/a.ex:1-2 {GONE} Debug helper\n"));
        tmp.file("proj/lib/a.ex", "x\ny\nz\n");
        let response = run_in(&tmp);
        assert_eq!(
            response,
            RelocateResponse {
                status: Status::ProblemsFound,
                excuse_file: "test-excuses.txt".to_string(),
                moved: vec![],
                unresolved: vec![no_match(entry(6, "lib/a.ex", (1, 2), GONE, "Debug helper"))],
                max_entry_problems_shown: 5,
            }
        );
    }

    #[test]
    fn a_change_of_indentation_is_not_a_match() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} r\n"));
        tmp.file("proj/lib/a.ex", "x\n  a\n  b\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.unresolved,
            vec![no_match(entry(6, "lib/a.ex", (1, 2), &ab, "r"))]
        );
    }

    #[test]
    fn a_block_longer_than_the_file() {
        let block = h("a\nb\nc");
        let tmp = project(&format!(
            "lib/a.ex:1-3 {block} longer\nlib/empty.ex:1 {} empty\n",
            h("a")
        ));
        tmp.file("proj/lib/a.ex", "a\nb\n");
        tmp.file("proj/lib/empty.ex", "");
        let response = run_in(&tmp);
        assert_eq!(
            response.unresolved,
            vec![
                no_match(entry(6, "lib/a.ex", (1, 3), &block, "longer")),
                no_match(entry(7, "lib/empty.ex", (1, 1), &h("a"), "empty")),
            ]
        );
    }

    #[test]
    fn several_matches() {
        let a = h("a");
        let tmp = project(&format!("lib/a.ex:2 {a} r\n"));
        tmp.file("proj/lib/a.ex", "a\nx\na\n");
        let response = run_in(&tmp);
        assert_eq!(response.status, Status::ProblemsFound);
        assert_eq!(
            response.unresolved,
            vec![several(
                entry(6, "lib/a.ex", (2, 2), &a, "r"),
                vec![at("lib/a.ex", (1, 1)), at("lib/a.ex", (3, 3))],
                2
            )]
        );
    }

    #[test]
    fn overlapping_windows_are_several_matches() {
        let aa = h("a\na");
        let tmp = project(&format!("lib/a.ex:5-6 {aa} r\n"));
        tmp.file("proj/lib/a.ex", "a\na\na\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.unresolved,
            vec![several(
                entry(6, "lib/a.ex", (5, 6), &aa, "r"),
                vec![at("lib/a.ex", (1, 2)), at("lib/a.ex", (2, 3))],
                2
            )]
        );
    }

    #[test]
    fn blank_blocks_match_every_blank_window() {
        let blank = h("\n");
        let tmp = project(&format!("lib/a.ex:1 {blank} blank\n"));
        tmp.file("proj/lib/a.ex", "x\n\ny\n  \t\nz\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.unresolved,
            vec![several(
                entry(6, "lib/a.ex", (1, 1), &blank, "blank"),
                vec![at("lib/a.ex", (2, 2)), at("lib/a.ex", (4, 4))],
                2
            )]
        );
    }

    #[test]
    fn at_most_five_matches_are_given() {
        let a = h("a");
        let lines = |count: u32| -> Vec<MatchRange> {
            (1..=count)
                .map(|line| at("lib/a.ex", (line, line)))
                .collect()
        };
        for (count, given) in [(5, 5), (6, 5), (12, 5)] {
            let tmp = project(&format!("lib/a.ex:40 {a} r\n"));
            tmp.file("proj/lib/a.ex", "a\n".repeat(count as usize));
            let response = run_in(&tmp);
            assert_eq!(
                response.unresolved,
                vec![several(
                    entry(6, "lib/a.ex", (40, 40), &a, "r"),
                    lines(given),
                    count
                )],
                "{count} matches"
            );
        }
    }

    #[test]
    fn the_first_matches_in_the_order_of_their_lines() {
        let ab = h("a\nb");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} r\n"));
        tmp.file(
            "proj/lib/a.ex",
            "x\nx\na\nb\na\nb\nx\na\nb\nx\nx\na\nb\na\nb\na\nb\na\nb\n",
        );
        let response = run_in(&tmp);
        assert_eq!(
            response.unresolved,
            vec![several(
                entry(6, "lib/a.ex", (1, 2), &ab, "r"),
                vec![
                    at("lib/a.ex", (3, 4)),
                    at("lib/a.ex", (5, 6)),
                    at("lib/a.ex", (8, 9)),
                    at("lib/a.ex", (12, 13)),
                    at("lib/a.ex", (14, 15)),
                ],
                7
            )]
        );
    }

    #[test]
    fn moved_and_unresolved_entries_together() {
        let ab = h("a\nb");
        let a = h("a");
        let tmp = project(&format!(
            "lib/z.ex:1 {GONE} gone\nlib/b.ex:9 {a} several\nlib/a.ex:1-2 {ab} moves\n"
        ));
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        tmp.file("proj/lib/b.ex", "a\na\n");
        tmp.file("proj/lib/z.ex", "z\n");
        let response = run_in(&tmp);
        assert_eq!(
            response,
            RelocateResponse {
                status: Status::ProblemsFound,
                excuse_file: "test-excuses.txt".to_string(),
                moved: vec![moved(
                    entry(8, "lib/a.ex", (2, 3), &ab, "moves"),
                    "lib/a.ex:1-2"
                )],
                unresolved: vec![
                    no_match(entry(6, "lib/z.ex", (1, 1), GONE, "gone")),
                    several(
                        entry(7, "lib/b.ex", (9, 9), &a, "several"),
                        vec![at("lib/b.ex", (1, 1)), at("lib/b.ex", (2, 2))],
                        2
                    ),
                ],
                max_entry_problems_shown: 5,
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:2-3       {ab} moves\n\nlib/b.ex\n:9         {a} several\n\nlib/z.ex\n:1         {GONE} gone\n"
            )
        );
    }

    #[test]
    fn limit_of_the_frontmatter() {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "x\n");
        tmp.file(
            "proj/test-excuses.txt",
            format!("+++\nversion = 2\nmax_entry_problems_shown = 2\n+++\nlib/a.ex:1 {GONE} r\n"),
        );
        let response = run_in(&tmp);
        assert_eq!(response.max_entry_problems_shown, 2);
        assert_eq!(response.unresolved.len(), 1);
    }
}

mod conflicts {
    use super::*;

    #[test]
    fn overlap_with_an_entry_that_stays() {
        let ab = h("a\nb");
        let b = h("b");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} moves\nlib/a.ex:4 {b} sound\n"));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(response.status, Status::ProblemsFound);
        assert_eq!(response.moved, vec![]);
        assert_eq!(
            response.unresolved,
            vec![overlap(
                entry(6, "lib/a.ex", (1, 2), &ab, "moves"),
                at("lib/a.ex", (3, 4)),
                vec![other(7, "lib/a.ex:4")]
            )]
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:1-2 {ab} moves\nlib/a.ex:4 {b} sound\n")
        );
    }

    #[test]
    fn overlap_names_every_entry_at_the_target_in_file_order() {
        let block = h("a\nb\nc");
        let tmp = project(&format!(
            "lib/a.ex:6 {} last\nlib/a.ex:1-3 {block} moves\nlib/a.ex:4 {} first\n./lib/a.ex:5-7 {GONE} stale\n",
            h("c"),
            h("a")
        ));
        tmp.file("proj/lib/a.ex", "x\ny\nz\na\nb\nc\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.unresolved,
            vec![
                overlap(
                    entry(7, "lib/a.ex", (1, 3), &block, "moves"),
                    at("lib/a.ex", (4, 6)),
                    vec![
                        other(6, "lib/a.ex:6"),
                        other(8, "lib/a.ex:4"),
                        other(9, "lib/a.ex:5-7"),
                    ]
                ),
                no_match(entry(9, "lib/a.ex", (5, 7), GONE, "stale")),
            ]
        );
    }

    #[test]
    fn overlap_with_entries_that_have_problems_of_their_own() {
        let ab = h("a\nb");
        let tmp = project(&format!(
            "lib/a.ex:1-2 {ab} moves\nlib/a.ex:4-9 {GONE} past the end\n"
        ));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.unresolved,
            vec![
                overlap(
                    entry(6, "lib/a.ex", (1, 2), &ab, "moves"),
                    at("lib/a.ex", (3, 4)),
                    vec![other(7, "lib/a.ex:4-9")]
                ),
                no_match(entry(7, "lib/a.ex", (4, 9), GONE, "past the end")),
            ]
        );
    }

    #[test]
    fn overlap_with_an_entry_that_cannot_move_in_turn_blocks_another_one() {
        let x = h("x1\nx2");
        let p = h("p1\np2");
        let tmp = project(&format!(
            "lib/a.ex:1-2 {x} first\nlib/a.ex:5-6 {GONE} stuck\nlib/a.ex:7-8 {p} second\n"
        ));
        tmp.file("proj/lib/a.ex", "p1\np2\nw1\nw2\nx1\nx2\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved, vec![]);
        assert_eq!(
            response.unresolved,
            vec![
                overlap(
                    entry(6, "lib/a.ex", (1, 2), &x, "first"),
                    at("lib/a.ex", (5, 6)),
                    vec![other(7, "lib/a.ex:5-6")]
                ),
                no_match(entry(7, "lib/a.ex", (5, 6), GONE, "stuck")),
                overlap(
                    entry(8, "lib/a.ex", (7, 8), &p, "second"),
                    at("lib/a.ex", (1, 2)),
                    vec![other(6, "lib/a.ex:1-2")]
                ),
            ]
        );
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}lib/a.ex:1-2 {x} first\nlib/a.ex:5-6 {GONE} stuck\nlib/a.ex:7-8 {p} second\n"
            )
        );
    }

    #[test]
    fn duplicate_entries_are_a_repeated_match() {
        let ab = h("a\nb");
        let tmp = project(&format!(
            "lib/a.ex:1-2 {ab} first\n./lib/a.ex:1-2 {ab} second\n"
        ));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(response.status, Status::ProblemsFound);
        assert_eq!(response.moved, vec![]);
        assert_eq!(
            response.unresolved,
            vec![
                repeated(
                    entry(6, "lib/a.ex", (1, 2), &ab, "first"),
                    at("lib/a.ex", (3, 4)),
                    vec![other(7, "lib/a.ex:1-2")]
                ),
                repeated(
                    entry(7, "lib/a.ex", (1, 2), &ab, "second"),
                    at("lib/a.ex", (3, 4)),
                    vec![other(6, "lib/a.ex:1-2")]
                ),
            ]
        );
    }

    #[test]
    fn three_entries_with_the_same_code() {
        let a = h("a");
        let tmp = project(&format!(
            "lib/a.ex:1 {a} one\nlib/a.ex:3 {a} two\nlib/a.ex:5 {a} three\n"
        ));
        tmp.file("proj/lib/a.ex", "x\ny\nz\na\n");
        let response = run_in(&tmp);
        let target = at("lib/a.ex", (4, 4));
        assert_eq!(
            response.unresolved,
            vec![
                repeated(
                    entry(6, "lib/a.ex", (1, 1), &a, "one"),
                    target.clone(),
                    vec![other(7, "lib/a.ex:3"), other(8, "lib/a.ex:5")]
                ),
                repeated(
                    entry(7, "lib/a.ex", (3, 3), &a, "two"),
                    target.clone(),
                    vec![other(6, "lib/a.ex:1"), other(8, "lib/a.ex:5")]
                ),
                repeated(
                    entry(8, "lib/a.ex", (5, 5), &a, "three"),
                    target,
                    vec![other(6, "lib/a.ex:1"), other(7, "lib/a.ex:3")]
                ),
            ]
        );
    }

    #[test]
    fn targets_sharing_some_lines_are_a_repeated_match() {
        let ab = h("a\nb");
        let bc = h("b\nc");
        let tmp = project(&format!("lib/a.ex:1-2 {ab} ab\nlib/a.ex:8-9 {bc} bc\n"));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\nc\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.unresolved,
            vec![
                repeated(
                    entry(6, "lib/a.ex", (1, 2), &ab, "ab"),
                    at("lib/a.ex", (3, 4)),
                    vec![other(7, "lib/a.ex:8-9")]
                ),
                repeated(
                    entry(7, "lib/a.ex", (8, 9), &bc, "bc"),
                    at("lib/a.ex", (4, 5)),
                    vec![other(6, "lib/a.ex:1-2")]
                ),
            ]
        );
    }

    #[test]
    fn entries_of_a_repeated_match_stay_and_can_block_another_one() {
        let a = h("a");
        let cd = h("c\nd");
        let tmp = project(&format!(
            "lib/a.ex:1 {a} one\nlib/a.ex:2 {a} two\nlib/a.ex:7-8 {cd} blocked\n"
        ));
        tmp.file("proj/lib/a.ex", "c\nd\nx\na\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved, vec![]);
        assert_eq!(
            response.unresolved,
            vec![
                repeated(
                    entry(6, "lib/a.ex", (1, 1), &a, "one"),
                    at("lib/a.ex", (4, 4)),
                    vec![other(7, "lib/a.ex:2")]
                ),
                repeated(
                    entry(7, "lib/a.ex", (2, 2), &a, "two"),
                    at("lib/a.ex", (4, 4)),
                    vec![other(6, "lib/a.ex:1")]
                ),
                overlap(
                    entry(8, "lib/a.ex", (7, 8), &cd, "blocked"),
                    at("lib/a.ex", (1, 2)),
                    vec![other(6, "lib/a.ex:1"), other(7, "lib/a.ex:2")]
                ),
            ]
        );
    }

    #[test]
    fn a_repeated_match_does_not_stop_other_moves() {
        let a = h("a");
        let cd = h("c\nd");
        let tmp = project(&format!(
            "lib/a.ex:1 {a} one\nlib/a.ex:2 {a} two\nlib/a.ex:3-4 {cd} moves\n"
        ));
        tmp.file("proj/lib/a.ex", "x\ny\nz\na\nc\nd\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(8, "lib/a.ex", (5, 6), &cd, "moves"),
                "lib/a.ex:3-4"
            )]
        );
        assert_eq!(response.unresolved.len(), 2);
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:1         {a} one\n:2         {a} two\n:5-6       {cd} moves\n"
            )
        );
    }

    #[test]
    fn entries_of_other_files_never_conflict() {
        let ab = h("a\nb");
        let b = h("b");
        let tmp = project(&format!(
            "lib/a.ex:1-2 {ab} moves\nlib/b.ex:4 {b} other file\n"
        ));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\n");
        tmp.file("proj/lib/b.ex", "x\ny\nz\nb\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved.len(), 1);
        assert_eq!(response.unresolved, vec![]);
    }

    #[test]
    fn paths_are_compared_once_resolved() {
        let ab = h("a\nb");
        let b = h("b");
        let tmp = project(&format!(
            "lib/a.ex:1-2 {ab} moves\n./lib/x/../a.ex:4 {b} same file\n"
        ));
        tmp.file("proj/lib/a.ex", "x\ny\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(
            response.unresolved,
            vec![overlap(
                entry(6, "lib/a.ex", (1, 2), &ab, "moves"),
                at("lib/a.ex", (3, 4)),
                vec![other(7, "lib/a.ex:4")]
            )]
        );
    }
}

// A project committed with its excuse file and `lib/a.ex`, every entry sound.
fn committed(body: &str, source: &str) -> TestDir {
    let tmp = TestDir::new();
    let excuses = format!("{FRONTMATTER}{body}");
    committed_repo(
        &tmp,
        "proj",
        &[("test-excuses.txt", &excuses), ("lib/a.ex", source)],
    );
    let response = run_in(&tmp);
    assert_eq!(
        (response.moved, response.unresolved),
        (vec![], vec![]),
        "the entries committed are up to date"
    );
    tmp
}

fn since(tmp: &TestDir, baseline: &str) -> RelocateOptions {
    RelocateOptions {
        git_baseline: Some(baseline.to_string()),
        ..options(&tmp.path("proj"))
    }
}

mod code_at_several_places_followed_from_a_commit {
    use super::*;

    #[test]
    fn lines_inserted_above_so_that_the_other_copy_is_the_closest() {
        let a = h("a");
        let tmp = committed(&format!("lib/a.ex:5 {a} r\n"), "a\nx\ny\nz\na\n");
        tmp.file("proj/lib/a.ex", "new1\nnew2\nnew3\na\nx\ny\nz\na\n");
        assert_eq!(
            run_in(&tmp),
            RelocateResponse {
                status: Status::Ok,
                excuse_file: "test-excuses.txt".to_string(),
                moved: vec![moved(entry(6, "lib/a.ex", (8, 8), &a, "r"), "lib/a.ex:5")],
                unresolved: vec![],
                max_entry_problems_shown: 5,
            }
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:8         {a} r\n")
        );
    }

    #[test]
    fn lines_inserted_removed_and_changed_around_the_entry() {
        let ab = h("a\nb");
        let tmp = committed(
            &format!("lib/a.ex:7-8 {ab} r\n"),
            "one\ntwo\na\nb\nthree\nfour\na\nb\nfive\nsix\na\nb\n",
        );
        tmp.file(
            "proj/lib/a.ex",
            "new1\nnew2\nnew3\none\nTWO\na\nb\nfour\na\nb\nFIVE\nnew4\nsix\na\nb\n",
        );
        let response = run_in(&tmp);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (9, 10), &ab, "r"),
                "lib/a.ex:7-8"
            )]
        );
    }

    #[test]
    fn its_own_copy_is_the_last_of_seven() {
        let a = h("a");
        let source = "a\nx1\na\nx2\na\nx3\na\nx4\na\nx5\na\nx6\na\n";
        let tmp = committed(&format!("lib/a.ex:13 {a} r\n"), source);
        tmp.file("proj/lib/a.ex", format!("new\n{source}"));
        let response = run_in(&tmp);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (14, 14), &a, "r"),
                "lib/a.ex:13"
            )]
        );
    }

    #[test]
    fn lines_removed_so_that_the_old_range_is_past_the_end_of_the_file() {
        let a = h("a");
        let tmp = committed(&format!("lib/a.ex:6 {a} r\n"), "x\ny\nz\na\nw\na\n");
        tmp.file("proj/lib/a.ex", "a\nw\na\n");
        let response = run_in(&tmp);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(entry(6, "lib/a.ex", (3, 3), &a, "r"), "lib/a.ex:6")]
        );
    }

    #[test]
    fn only_trailing_whitespace_or_line_endings_changed_on_its_lines() {
        let ab = h("a\nb");
        let tmp = committed(&format!("lib/a.ex:5-6 {ab} r\n"), "x\na\nb\ny\na\nb\nz\n");
        tmp.file("proj/lib/a.ex", "new\nx\na\nb\ny\na  \nb\r\nz\n");
        let response = run_in(&tmp);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (6, 7), &ab, "r"),
                "lib/a.ex:5-6"
            )]
        );
    }

    #[test]
    fn already_relocated_since_the_commit_then_lines_inserted_again() {
        let a = h("a");
        let tmp = committed(&format!("lib/a.ex:4 {a} r\n"), "x\na\ny\na\n");
        // Relocated to line 5 after a first line was inserted.
        tmp.file(
            "proj/test-excuses.txt",
            format!("{FRONTMATTER}\nlib/a.ex\n:5         {a} r\n"),
        );
        tmp.file("proj/lib/a.ex", "new2\nnew1\nx\na\ny\na\n");
        let response = run_in(&tmp);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(entry(8, "lib/a.ex", (6, 6), &a, "r"), "lib/a.ex:5")]
        );
    }

    #[test]
    fn its_lines_were_removed() {
        let a = h("a");
        let tmp = committed(&format!("lib/a.ex:3 {a} r\n"), "a\nx\na\ny\na\n");
        tmp.file("proj/lib/a.ex", "new\na\nx\ny\na\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved, vec![]);
        assert_eq!(
            response.unresolved,
            vec![several(
                entry(6, "lib/a.ex", (3, 3), &a, "r"),
                vec![at("lib/a.ex", (2, 2)), at("lib/a.ex", (5, 5))],
                2
            )]
        );
    }

    #[test]
    fn a_line_was_inserted_between_its_lines() {
        let ab = h("a\nb");
        let tmp = committed(
            &format!("lib/a.ex:4-5 {ab} r\n"),
            "a\nb\nx\na\nb\ny\na\nb\n",
        );
        tmp.file("proj/lib/a.ex", "a\nb\nx\na\nnew\nb\ny\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved, vec![]);
        assert_eq!(
            response.unresolved,
            vec![several(
                entry(6, "lib/a.ex", (4, 5), &ab, "r"),
                vec![at("lib/a.ex", (1, 2)), at("lib/a.ex", (8, 9))],
                2
            )]
        );
    }

    #[test]
    fn a_target_that_shares_lines_with_an_entry_that_stays() {
        let ab = h("a\nb");
        let b = h("b");
        let tmp = committed(&format!("lib/a.ex:4-5 {ab} r\n"), "a\nb\nx\na\nb\n");
        tmp.file(
            "proj/test-excuses.txt",
            format!("{FRONTMATTER}lib/a.ex:4-5 {ab} r\nlib/a.ex:6 {b} stays\n"),
        );
        tmp.file("proj/lib/a.ex", "new\na\nb\nx\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved, vec![]);
        assert_eq!(
            response.unresolved,
            vec![overlap(
                entry(6, "lib/a.ex", (4, 5), &ab, "r"),
                at("lib/a.ex", (5, 6)),
                vec![other(7, "lib/a.ex:6")]
            )]
        );
    }

    #[test]
    fn two_entries_with_the_same_code_and_different_reasons() {
        let a = h("a");
        let kept = format!("lib/a.ex:5 {a} last\nlib/a.ex:1 {a} first\n");
        let tmp = committed(
            &format!("{kept}lib/a.ex:3 {a} removed\n"),
            "a\nx\na\ny\na\n",
        );
        // Without the reasons, the commit has three places for two entries.
        tmp.file("proj/test-excuses.txt", format!("{FRONTMATTER}{kept}"));
        tmp.file("proj/lib/a.ex", "new\na\nx\na\ny\na\n");
        let response = run_in(&tmp);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![
                moved(entry(6, "lib/a.ex", (6, 6), &a, "last"), "lib/a.ex:5"),
                moved(entry(7, "lib/a.ex", (2, 2), &a, "first"), "lib/a.ex:1"),
            ]
        );
    }
}

mod identical_entries_followed_from_a_commit {
    use super::*;

    #[test]
    fn two_stale_entries_take_the_two_places_in_the_order_of_their_lines() {
        let a = h("a");
        let tmp = committed(
            &format!("lib/a.ex:5 {a} r\nlib/a.ex:1 {a} r\n"),
            "a\nx\na\ny\na\n",
        );
        tmp.file("proj/lib/a.ex", "new\na\nx\na\ny\na\n");
        let response = run_in(&tmp);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![
                moved(entry(6, "lib/a.ex", (6, 6), &a, "r"), "lib/a.ex:5"),
                moved(entry(7, "lib/a.ex", (2, 2), &a, "r"), "lib/a.ex:1"),
            ]
        );
    }

    #[test]
    fn one_looks_sound_and_the_other_one_takes_the_place_left() {
        let a = h("a");
        let tmp = committed(
            &format!("lib/a.ex:1 {a} r\nlib/a.ex:3 {a} r\n"),
            "a\nx\na\ny\n",
        );
        tmp.file("proj/lib/a.ex", "new1\nnew2\na\nx\na\ny\n");
        let response = run_in(&tmp);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(entry(6, "lib/a.ex", (5, 5), &a, "r"), "lib/a.ex:1")]
        );
    }

    #[test]
    fn one_more_added_since_the_commit_all_stale() {
        let a = h("a");
        let tmp = committed(
            &format!("lib/a.ex:1 {a} r\nlib/a.ex:3 {a} r\n"),
            "a\nx\na\ny\na\n",
        );
        tmp.file(
            "proj/test-excuses.txt",
            format!("{FRONTMATTER}lib/a.ex:1 {a} r\nlib/a.ex:3 {a} r\nlib/a.ex:5 {a} r\n"),
        );
        tmp.file("proj/lib/a.ex", "new\na\nx\na\ny\na\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved, vec![]);
        let matches = [2, 4, 6].map(|line| at("lib/a.ex", (line, line)));
        assert_eq!(
            response.unresolved,
            [(6, 1), (7, 3), (8, 5)]
                .map(|(line, start)| several(
                    entry(line, "lib/a.ex", (start, start), &a, "r"),
                    matches.to_vec(),
                    3
                ))
                .to_vec()
        );
    }

    #[test]
    fn one_removed_since_the_commit() {
        let a = h("a");
        let tmp = committed(
            &format!("lib/a.ex:1 {a} r\nlib/a.ex:3 {a} r\n"),
            "a\nx\na\ny\n",
        );
        tmp.file(
            "proj/test-excuses.txt",
            format!("{FRONTMATTER}lib/a.ex:3 {a} r\n"),
        );
        tmp.file("proj/lib/a.ex", "new\na\nx\na\ny\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved, vec![]);
        assert_eq!(
            response.unresolved,
            vec![several(
                entry(6, "lib/a.ex", (3, 3), &a, "r"),
                vec![at("lib/a.ex", (2, 2)), at("lib/a.ex", (4, 4))],
                2
            )]
        );
    }

    #[test]
    fn one_added_since_the_commit_and_sound_at_its_own_copy() {
        let a = h("a");
        let tmp = committed(&format!("lib/a.ex:1 {a} r\n"), "a\nx\na\n");
        tmp.file(
            "proj/test-excuses.txt",
            format!("{FRONTMATTER}lib/a.ex:1 {a} r\nlib/a.ex:4 {a} r\n"),
        );
        tmp.file("proj/lib/a.ex", "new\na\nx\na\n");
        let response = run_in(&tmp);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(entry(6, "lib/a.ex", (2, 2), &a, "r"), "lib/a.ex:1")]
        );
    }
}

mod repository_layouts {
    use super::*;

    #[test]
    fn the_excuse_file_in_a_subdirectory_of_the_repository() {
        let a = h("a");
        let tmp = TestDir::new();
        let excuses = format!("{FRONTMATTER}lib/a.ex:3 {a} r\n");
        committed_repo(
            &tmp,
            "repo",
            &[
                ("proj/test-excuses.txt", &excuses),
                ("proj/lib/a.ex", "a\nx\na\n"),
            ],
        );
        tmp.file("repo/proj/lib/a.ex", "new\na\nx\na\n");
        let response = run(&options(&tmp.path("repo/proj")));
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(entry(6, "lib/a.ex", (4, 4), &a, "r"), "lib/a.ex:3")]
        );
    }

    #[test]
    fn a_linked_worktree_of_the_repository() {
        let a = h("a");
        let tmp = committed(&format!("lib/a.ex:3 {a} r\n"), "a\nx\na\n");
        let linked = tmp.path("linked");
        git(
            &tmp.path("proj"),
            &["worktree", "add", "--quiet", "--detach", &linked],
        );
        tmp.file("linked/lib/a.ex", "new\na\nx\na\n");
        let response = run(&options(&linked));
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(entry(6, "lib/a.ex", (4, 4), &a, "r"), "lib/a.ex:3")]
        );
    }
}

#[test]
fn an_excuse_file_named_through_a_symlinked_directory_is_followed_from_a_commit() {
    let a = h("a");
    let tmp = committed(&format!("lib/a.ex:3 {a} r\n"), "a\nx\na\n");
    symlink(tmp.path("proj"), tmp.path("link")).expect("creating a symlink");
    tmp.file("proj/lib/a.ex", "new\na\nx\na\n");
    let response = run(&RelocateOptions {
        exfile: Some("link/test-excuses.txt".to_string()),
        ..options(&tmp.path(""))
    });
    assert_eq!(response.unresolved, vec![]);
    assert_eq!(
        response.moved,
        vec![moved(
            entry(6, "link/lib/a.ex", (4, 4), &a, "r"),
            "link/lib/a.ex:3"
        )]
    );
}

mod source_changed_by_the_latest_commit_without_the_excuse_file {
    use super::*;

    // Two commits: the entry is up to date in the first one, tagged `before`, and
    // stale in the second one.
    fn two_commits() -> TestDir {
        let tmp = committed(&format!("lib/a.ex:3 {} r\n", h("a")), "a\nx\na\n");
        let root = tmp.path("proj");
        git(
            &root,
            &[
                "-c",
                "tag.gpgsign=false",
                "tag",
                "--annotate",
                "before",
                "-m",
                "before",
            ],
        );
        tmp.file("proj/lib/a.ex", "new\na\nx\na\n");
        git(&root, &["commit", "--quiet", "--all", "-m", "source only"]);
        tmp
    }

    fn assert_moves(response: &RelocateResponse) {
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (4, 4), &h("a"), "r"),
                "lib/a.ex:3"
            )]
        );
    }

    #[test]
    fn no_option() {
        let response = run_in(&two_commits());
        assert_eq!(response.moved, vec![]);
        assert_eq!(
            response.unresolved,
            vec![several(
                entry(6, "lib/a.ex", (3, 3), &h("a"), "r"),
                vec![at("lib/a.ex", (2, 2)), at("lib/a.ex", (4, 4))],
                2
            )]
        );
    }

    #[test]
    fn the_abbreviated_hash_of_the_commit_before() {
        let tmp = two_commits();
        let hash = git(&tmp.path("proj"), &["rev-parse", "--short", "HEAD~1"]);
        assert_moves(&run(&since(&tmp, hash.trim())));
    }

    #[test]
    fn an_annotated_tag_of_the_commit_before() {
        assert_moves(&run(&since(&two_commits(), "before")));
    }
}

mod nothing_to_compare_with {
    use super::*;

    // Adds a stale entry whose code is at lines 2 and 4 to the working tree, and checks
    // that it stays.
    fn assert_several_matches(tmp: &TestDir) {
        let a = h("a");
        tmp.file(
            "proj/test-excuses.txt",
            format!("{FRONTMATTER}lib/a.ex:3 {a} r\n"),
        );
        tmp.file("proj/lib/a.ex", "new\na\nx\na\n");
        let response = run_in(tmp);
        assert_eq!(response.moved, vec![]);
        assert_eq!(
            response.unresolved,
            vec![several(
                entry(6, "lib/a.ex", (3, 3), &a, "r"),
                vec![at("lib/a.ex", (2, 2)), at("lib/a.ex", (4, 4))],
                2
            )]
        );
    }

    fn repo(files: &[(&str, &str)]) -> TestDir {
        let tmp = TestDir::new();
        committed_repo(&tmp, "proj", files);
        tmp
    }

    #[test]
    fn a_repository_without_a_commit() {
        let tmp = TestDir::new();
        git(&tmp.dir("proj"), &["init", "--quiet"]);
        assert_several_matches(&tmp);
    }

    #[test]
    fn the_commit_does_not_hold_the_excuse_file() {
        assert_several_matches(&repo(&[("lib/a.ex", "a\nx\na\n")]));
    }

    #[test]
    fn the_commit_does_not_hold_the_source_file() {
        let excuses = format!("{FRONTMATTER}lib/a.ex:3 {} r\n", h("a"));
        assert_several_matches(&repo(&[("test-excuses.txt", &excuses)]));
    }

    #[test]
    fn the_commit_does_not_hold_the_entry() {
        assert_several_matches(&repo(&[
            ("test-excuses.txt", FRONTMATTER),
            ("lib/a.ex", "a\nx\na\n"),
        ]));
    }

    #[test]
    fn the_commit_holds_an_invalid_excuse_file() {
        let excuses = format!(
            "{FRONTMATTER}lib/a.ex:3 {} r\nlib/a.ex:1 nothash r\n",
            h("a")
        );
        assert_several_matches(&repo(&[
            ("test-excuses.txt", &excuses),
            ("lib/a.ex", "a\nx\na\n"),
        ]));
    }
}

mod unusable_git_baseline {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_option_names_no_commit_and_no_entry_is_stale() {
        // Not sorted: writing the file would change it.
        let body = format!("lib/a.ex:2 {} x\nlib/a.ex:1 {} a\n", h("x"), h("a"));
        let tmp = committed(&body, "a\nx\n");
        assert_eq!(
            serde_json::to_value(error(&since(&tmp, "nope"))).expect("encoding"),
            json!({
                "code": "git_baseline_unusable",
                "message": "cannot use the git baseline nope",
                "details": {"baseline": "nope", "cause": "revspec 'nope' not found"},
            })
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn the_option_outside_a_git_repository() {
        let tmp = project(&format!("lib/a.ex:1 {} r\n", h("a")));
        tmp.file("proj/lib/a.ex", "a\n");
        assert_eq!(
            serde_json::to_value(error(&since(&tmp, "6f13c84"))).expect("encoding"),
            json!({
                "code": "git_baseline_unusable",
                "message": "cannot use the git baseline 6f13c84",
                "details": {"baseline": "6f13c84", "cause": "not in a git repository"},
            })
        );
    }

    #[test]
    fn git_cannot_read_the_source_file_of_the_commit() {
        let body = format!("lib/a.ex:3 {} r\n", h("a"));
        let tmp = committed(&body, "a\nx\na\n");
        let blob = git(&tmp.path("proj"), &["rev-parse", "HEAD:lib/a.ex"]);
        let (directory, file) = blob.trim().split_at(2);
        fs::remove_file(tmp.path(&format!("proj/.git/objects/{directory}/{file}")))
            .expect("removing the object of the source file");
        tmp.file("proj/lib/a.ex", "new\na\nx\na\n");
        let encoded = serde_json::to_value(error(&options(&tmp.path("proj")))).expect("encoding");
        assert_eq!(encoded["code"], "git_baseline_unusable");
        assert_eq!(encoded["details"]["baseline"], "HEAD");
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    // A repository git refuses to open, for its invalid configuration.
    fn broken_repository(body: &str) -> TestDir {
        let tmp = TestDir::new();
        committed_repo(&tmp, "proj", &[]);
        tmp.file("proj/.git/config", "[core\n");
        tmp.file("proj/test-excuses.txt", format!("{FRONTMATTER}{body}"));
        tmp
    }

    #[test]
    fn git_cannot_open_the_repository_and_an_entry_is_at_several_places() {
        let body = format!(
            "lib/a.ex:3 {} several\nlib/a.ex:1 {} moves\n",
            h("a"),
            h("b")
        );
        let tmp = broken_repository(&body);
        tmp.file("proj/lib/a.ex", "new\na\nx\na\nb\n");
        let encoded = serde_json::to_value(error(&options(&tmp.path("proj")))).expect("encoding");
        assert_eq!(encoded["code"], "git_baseline_unusable");
        assert_eq!(encoded["details"]["baseline"], "HEAD");
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn git_cannot_open_the_repository_and_entries_are_at_a_single_place() {
        let b = h("b");
        let tmp = broken_repository(&format!("lib/a.ex:1 {b} moves\n"));
        tmp.file("proj/lib/a.ex", "new\nb\n");
        let response = run_in(&tmp);
        assert_eq!(response.unresolved, vec![]);
        assert_eq!(
            response.moved,
            vec![moved(
                entry(6, "lib/a.ex", (2, 2), &b, "moves"),
                "lib/a.ex:1"
            )]
        );
    }
}

mod writing {
    use super::*;

    #[test]
    fn comments_move_with_their_entry() {
        let ab = h("a\nb");
        let c = h("c");
        let tmp = project(&format!(
            "# about c\nlib/a.ex:9 {c} c\n\n# about ab\nlib/a.ex:1-2 {ab} ab\n\n# trailing\n"
        ));
        tmp.file("proj/lib/a.ex", "c\nx\nx\nx\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved.len(), 2);
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n# about c\n:1         {c} c\n\n# about ab\n:5-6       {ab} ab\n\n# trailing\n"
            )
        );
    }

    #[test]
    fn the_file_is_written_sorted_and_normalized() {
        let ab = h("a\nb");
        let z = h("z");
        let tmp = project(&format!(
            "lib/a.ex:1 {z} z\r\n\r\n   lib/a.ex:+02-03\t{ab}   ab  \n"
        ));
        tmp.file("proj/lib/a.ex", "a\nb\nx\nz\n");
        run_in(&tmp);
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:1-2       {ab} ab\n:4         {z} z\n")
        );
    }

    #[test]
    fn the_frontmatter_is_kept_as_written() {
        let ab = h("a\nb");
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        tmp.file(
            "proj/test-excuses.txt",
            format!(
                "\u{FEFF}+++\r\n# the configuration\r\nversion = 2   # format\r\n+++\r\nlib/a.ex:1-2 {ab} r\r\n"
            ),
        );
        run_in(&tmp);
        assert_eq!(
            fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading"),
            format!(
                "+++\n# the configuration\nversion = 2   # format\n+++\n\nlib/a.ex\n:2-3       {ab} r\n"
            )
        );
    }
}

mod grouped_entries {
    use super::*;

    #[test]
    fn entries_sharing_a_path() {
        let ab = h("a\nb");
        let c = h("c");
        let tmp = project(&format!(
            "\nlib/a.ex\n# about ab\n:1-2       {ab} ab\n:3         {c} c\n"
        ));
        tmp.file("proj/lib/a.ex", "c\nx\na\nb\n");
        let response = run_in(&tmp);
        assert_eq!(response.moved.len(), 2);
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:1         {c} c\n\n# about ab\n:3-4       {ab} ab\n"
            )
        );
    }

    #[test]
    fn unresolved_entry_is_named_by_the_line_of_its_colon() {
        let tmp = project(&format!("\nlib/a.ex\n\n# why\n:1         {GONE} gone\n"));
        tmp.file("proj/lib/a.ex", "x\n");
        let response = run_in(&tmp);
        let json = serde_json::to_value(&response).expect("encoding");
        assert_eq!(json["unresolved"][0]["entry"]["line"], 10);
        assert_eq!(json["unresolved"][0]["entry"]["range"], "lib/a.ex:1");
    }

    #[test]
    fn version_1_file_becomes_version_2() {
        let ab = h("a\nb");
        let tmp = project("");
        let version_1 = FRONTMATTER.replace("version = 2", "version = 1");
        tmp.file(
            "proj/test-excuses.txt",
            format!("{version_1}lib/a.ex:1-2 {ab} r\n"),
        );
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        run_in(&tmp);
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {ab} r\n")
        );
    }

    #[test]
    fn version_1_file_is_left_untouched_when_nothing_moves() {
        let a = h("a");
        let tmp = project("");
        let version_1 = FRONTMATTER.replace("version = 2", "version = 1");
        let text = format!("{version_1}lib/a.ex:1 {a} r\n");
        tmp.file("proj/test-excuses.txt", &text);
        tmp.file("proj/lib/a.ex", "a\n");
        run_in(&tmp);
        assert_eq!(excuses(&tmp), text);
    }
}

mod errors {
    use super::*;

    #[test]
    fn no_excuse_file() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("empty");
        match error(&options(&cwd)) {
            Error::Discovery(DiscoveryError::NotFound { start }) => assert_eq!(start, cwd),
            other => panic!("expected the excuse file not found, got {other:?}"),
        }
    }

    #[test]
    fn missing_exfile_option_target() {
        let tmp = project("");
        let err = error(&RelocateOptions {
            exfile: Some("nope.txt".to_string()),
            ..options(&tmp.path("proj"))
        });
        assert_eq!(err.code(), "excuse_file_missing");
    }

    #[test]
    fn invalid_excuse_file() {
        let tmp = project("lib/a.ex:1 nothash r\n");
        assert_eq!(
            error(&options(&tmp.path("proj"))).code(),
            "excuse_file_invalid"
        );
    }

    #[test]
    fn unreadable_source_file() {
        let ab = h("a\nb");
        let body = format!("lib/a.ex:1-2 {ab} moves\nlib/b.ex:1 {GONE} unreadable\n");
        let tmp = project(&body);
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        let source = tmp.file("proj/lib/b.ex", "y\n");
        let locked = Locked::new(&source);
        match error(&options(&tmp.path("proj"))) {
            Error::Source(crate::entry_checks::EntryCheckError::Unreadable { path, .. }) => {
                assert_eq!(path, source)
            }
            other => panic!("expected an unreadable source, got {other:?}"),
        }
        drop(locked);
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn unwritable_excuse_file() {
        let ab = h("a\nb");
        let body = format!("lib/a.ex:1-2 {ab} r\n");
        let tmp = project(&body);
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        let path = tmp.path("proj/test-excuses.txt");
        let locked = Locked::read_only(&path);
        match error(&options(&tmp.path("proj"))) {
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
        tmp.file("proj/lib/a.ex", "x\n");
        tmp.file(
            "proj/test-excuses.txt",
            format!("+++\nversion = 2\ncolour = true\nshape = 1\n+++\nlib/a.ex:1 {GONE} r\n"),
        );
        let (result, warnings) = run_with(&options(&tmp.path("proj")));
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(warnings, vec![unknown("colour"), unknown("shape")]);
    }

    #[test]
    fn no_warning_without_unknown_keys() {
        let tmp = project("");
        let (_, warnings) = run_with(&options(&tmp.path("proj")));
        assert_eq!(warnings, vec![]);
    }
}

mod json {
    use super::*;
    use serde_json::json;

    const AB: &str = "c60f8ba575c1";

    fn response() -> RelocateResponse {
        RelocateResponse {
            status: Status::ProblemsFound,
            excuse_file: "test-excuses.txt".to_string(),
            moved: vec![moved(
                entry(6, "lib/a.ex", (14, 16), AB, "Debug helper"),
                "lib/a.ex:10-12",
            )],
            unresolved: vec![
                no_match(entry(7, "lib/a.ex", (20, 22), GONE, "Unreachable")),
                several(
                    entry(8, "lib/b.ex", (1, 1), AB, "Debug helper"),
                    vec![at("lib/b.ex", (3, 3))],
                    7,
                ),
                overlap(
                    entry(9, "lib/c.ex", (1, 2), AB, "Legacy"),
                    at("lib/c.ex", (5, 6)),
                    vec![other(12, "lib/c.ex:6")],
                ),
                repeated(
                    entry(13, "lib/d.ex", (1, 1), AB, "Duplicate"),
                    at("lib/d.ex", (3, 3)),
                    vec![other(14, "lib/d.ex:1")],
                ),
            ],
            max_entry_problems_shown: 2,
        }
    }

    fn entry_json(line: u32, range: &str, path: &str, lines: (u32, u32), reason: &str) -> Value {
        let hash = if reason == "Unreachable" { GONE } else { AB };
        json!({"line": line, "range": range, "path": path, "start": lines.0, "end": lines.1,
               "hash": hash, "reason": reason})
    }

    use serde_json::Value;

    #[test]
    fn response_from_the_spec() {
        assert_eq!(
            serde_json::to_value(response()).expect("encoding"),
            json!({
                "status": "problems_found",
                "excuse_file": "test-excuses.txt",
                "moved": [
                    {"line": 6, "range": "lib/a.ex:14-16", "path": "lib/a.ex", "start": 14,
                     "end": 16, "hash": AB, "reason": "Debug helper",
                     "previous_range": "lib/a.ex:10-12"},
                ],
                "unresolved": [
                    {"kind": "no_match",
                     "entry": entry_json(7, "lib/a.ex:20-22", "lib/a.ex", (20, 22), "Unreachable")},
                    {"kind": "several_matches",
                     "entry": entry_json(8, "lib/b.ex:1", "lib/b.ex", (1, 1), "Debug helper"),
                     "matches": [{"range": "lib/b.ex:3", "path": "lib/b.ex", "start": 3, "end": 3}],
                     "match_count": 7},
                    {"kind": "overlap",
                     "entry": entry_json(9, "lib/c.ex:1-2", "lib/c.ex", (1, 2), "Legacy"),
                     "match": {"range": "lib/c.ex:5-6", "path": "lib/c.ex", "start": 5, "end": 6},
                     "entries": [{"line": 12, "range": "lib/c.ex:6"}]},
                    {"kind": "repeated_match",
                     "entry": entry_json(13, "lib/d.ex:1", "lib/d.ex", (1, 1), "Duplicate"),
                     "match": {"range": "lib/d.ex:3", "path": "lib/d.ex", "start": 3, "end": 3},
                     "entries": [{"line": 14, "range": "lib/d.ex:1"}]},
                ],
            })
        );
    }

    #[test]
    fn keys_are_written_in_a_fixed_order() {
        let response = RelocateResponse {
            unresolved: vec![several(
                entry(8, "lib/b.ex", (1, 1), AB, "r"),
                vec![at("lib/b.ex", (3, 3))],
                7,
            )],
            ..response()
        };
        assert_eq!(
            serde_json::to_string(&response).expect("encoding"),
            "{\"status\":\"problems_found\",\"excuse_file\":\"test-excuses.txt\",\
             \"moved\":[{\"line\":6,\"range\":\"lib/a.ex:14-16\",\"path\":\"lib/a.ex\",\"start\":14,\"end\":16,\
             \"hash\":\"c60f8ba575c1\",\"reason\":\"Debug helper\",\"previous_range\":\"lib/a.ex:10-12\"}],\
             \"unresolved\":[{\"kind\":\"several_matches\",\"entry\":{\"line\":8,\"range\":\"lib/b.ex:1\",\
             \"path\":\"lib/b.ex\",\"start\":1,\"end\":1,\"hash\":\"c60f8ba575c1\",\"reason\":\"r\"},\
             \"matches\":[{\"range\":\"lib/b.ex:3\",\"path\":\"lib/b.ex\",\"start\":3,\"end\":3}],\
             \"match_count\":7}]}"
        );
    }

    #[test]
    fn empty_lists_are_written() {
        let response = RelocateResponse {
            status: Status::Ok,
            moved: vec![],
            unresolved: vec![],
            ..response()
        };
        assert_eq!(
            serde_json::to_string(&response).expect("encoding"),
            "{\"status\":\"ok\",\"excuse_file\":\"test-excuses.txt\",\"moved\":[],\"unresolved\":[]}"
        );
    }
}
