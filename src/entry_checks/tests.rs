use super::EntryProblem::{MissingFile, NotAFile, OutsideRoot, Overlap, PastEndOfFile, Stale};
use super::*;
use crate::excuse_hasher;
use crate::test_support::{Locked, TestDir};
use std::os::unix::fs::symlink;

// Hashes of known blocks, established in the hasher tests.
const A: &str = "e6c632b61e96"; // the line `a`
const A_B: &str = "c60f8ba575c1"; // the lines `a` and `b`
const BLANK: &str = "2d06800538d3"; // one blank line
const INDENTED: &str = "4dc1c286ea52"; // the lines `  a` and `\tb`
const NOT_UTF8: &str = "56e8c7c3d388"; // the line `\xFF\xFE`
const OTHER: &str = "0123456789ab"; // matches none of the blocks used here

fn entry(path: &str, range: (u32, u32), hash: &str) -> Entry {
    match Entry::new(path, range, hash, "a reason") {
        Ok(entry) => entry,
        Err(err) => panic!("building the entry {path}:{range:?} failed: {err:?}"),
    }
}

fn hash_of(content: &str, range: (u32, u32)) -> String {
    excuse_hasher::from_bytes(content.as_bytes())
        .hash_range(range)
        .expect("hashing a range of the test content")
}

fn check(root: &str, entries: &[Entry]) -> EntryChecks {
    match check_entries(root, entries) {
        Ok(checks) => checks,
        Err(err) => panic!("checking the entries failed: {err:?}"),
    }
}

fn assert_sound(root: &str, entries: &[Entry]) {
    let checks = check(root, entries);
    assert_eq!(checks.problems, vec![]);
    assert_eq!(checks.sound, (0..entries.len()).collect::<Vec<usize>>());
}

fn assert_one_problem(root: &str, entry: Entry, expected: EntryProblem) {
    let checks = check(root, &[entry]);
    assert_eq!(checks.problems, vec![expected]);
    assert_eq!(checks.sound, Vec::<usize>::new());
}

mod sound_entries {
    use super::*;

    #[test]
    fn no_entries() {
        let tmp = TestDir::new();
        let checks = check(&tmp.path(""), &[]);
        assert_eq!(checks.paths, Vec::<String>::new());
        assert_eq!(checks.problems, vec![]);
        assert_eq!(checks.sound, Vec::<usize>::new());
    }

    #[test]
    fn single_line_entry_matching_its_hash() {
        let tmp = TestDir::new();
        let file = tmp.file("lib/a.ex", "a\n");
        let checks = check(&tmp.path(""), &[entry("lib/a.ex", (1, 1), A)]);
        assert_eq!(checks.paths, vec![file]);
        assert_eq!(checks.problems, vec![]);
        assert_eq!(checks.sound, vec![0]);
    }

    #[test]
    fn range_in_the_middle_of_a_file() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "x\na\nb\ny\n");
        assert_sound(&tmp.path(""), &[entry("lib/a.ex", (2, 3), A_B)]);
    }

    #[test]
    fn range_at_the_start_and_at_the_end_of_a_file() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\nb\nx\na\nb\n");
        assert_sound(
            &tmp.path(""),
            &[
                entry("lib/a.ex", (1, 2), A_B),
                entry("lib/a.ex", (4, 5), A_B),
            ],
        );
    }

    #[test]
    fn range_covering_the_whole_file() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\nb\n");
        assert_sound(&tmp.path(""), &[entry("lib/a.ex", (1, 2), A_B)]);
    }

    #[test]
    fn last_line_without_newline() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "x\na");
        assert_sound(&tmp.path(""), &[entry("lib/a.ex", (2, 2), A)]);
    }

    #[test]
    fn crlf_and_trailing_whitespace_do_not_change_the_hash() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a  \r\nb\t\r\n");
        assert_sound(&tmp.path(""), &[entry("lib/a.ex", (1, 2), A_B)]);
    }

    #[test]
    fn leading_bom_is_ignored() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", b"\xEF\xBB\xBFa\nb\n");
        assert_sound(&tmp.path(""), &[entry("lib/a.ex", (1, 2), A_B)]);
    }

    #[test]
    fn content_that_is_not_utf8() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", b"\xFF\xFE\na\n");
        assert_sound(
            &tmp.path(""),
            &[
                entry("lib/a.ex", (1, 1), NOT_UTF8),
                entry("lib/a.ex", (2, 2), A),
            ],
        );
    }

    #[test]
    fn indentation_is_part_of_the_hash() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "  a\n\tb\n");
        assert_sound(&tmp.path(""), &[entry("lib/a.ex", (1, 2), INDENTED)]);
    }

    #[test]
    fn range_of_blank_lines_is_sound() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n\n  \nb\n");
        assert_sound(
            &tmp.path(""),
            &[
                entry("lib/a.ex", (2, 2), BLANK),
                entry("lib/a.ex", (3, 3), BLANK),
            ],
        );
    }

    #[test]
    fn entries_in_several_files() {
        let tmp = TestDir::new();
        let a = tmp.file("lib/a.ex", "a\n");
        let b = tmp.file("lib/deep/b.ex", "x\na\nb\n");
        let c = tmp.file("c.ex", "\n");
        let checks = check(
            &tmp.path(""),
            &[
                entry("lib/deep/b.ex", (2, 3), A_B),
                entry("c.ex", (1, 1), BLANK),
                entry("lib/a.ex", (1, 1), A),
            ],
        );
        assert_eq!(checks.paths, vec![b, c, a]);
        assert_eq!(checks.problems, vec![]);
        assert_eq!(checks.sound, vec![0, 1, 2]);
    }

    #[test]
    fn identical_blocks_in_one_file() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\na\na\n");
        assert_sound(
            &tmp.path(""),
            &[
                entry("lib/a.ex", (1, 1), A),
                entry("lib/a.ex", (2, 2), A),
                entry("lib/a.ex", (3, 3), A),
            ],
        );
    }

    #[test]
    fn path_with_spaces_and_unicode() {
        let tmp = TestDir::new();
        let file = tmp.file("docs été/my file 日本.ex", "a\n");
        let checks = check(
            &tmp.path(""),
            &[entry("docs été/my file 日本.ex", (1, 1), A)],
        );
        assert_eq!(checks.paths, vec![file]);
        assert_eq!(checks.sound, vec![0]);
    }

    #[test]
    fn paths_are_resolved_against_the_root() {
        let tmp = TestDir::new();
        let file = tmp.file("lib/a.ex", "a\n");
        let absolute = file.clone();
        let entries = [
            entry("./lib/a.ex", (1, 1), A),
            entry("lib/../lib/a.ex", (1, 1), A),
            entry("lib//a.ex", (1, 1), A),
            entry(&absolute, (1, 1), A),
        ];
        let checks = check(&tmp.path(""), &entries);
        assert_eq!(
            checks.paths,
            vec![file.clone(), file.clone(), file.clone(), file]
        );
        assert_eq!(checks.sound, vec![0, 1, 2, 3]);
    }

    #[test]
    fn root_in_a_subdirectory() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "x\n");
        let file = tmp.file("apps/web/lib/a.ex", "a\n");
        let checks = check(&tmp.path("apps/web"), &[entry("lib/a.ex", (1, 1), A)]);
        assert_eq!(checks.paths, vec![file]);
        assert_eq!(checks.problems, vec![]);
        assert_eq!(checks.sound, vec![0]);
    }

    #[test]
    fn symlink_inside_the_root_is_read_through() {
        let tmp = TestDir::new();
        let target = tmp.file("elsewhere/real.ex", "a\n");
        tmp.dir("proj/lib");
        let link = tmp.path("proj/lib/a.ex");
        symlink(&target, &link).expect("creating a symlink");
        let checks = check(&tmp.path("proj"), &[entry("lib/a.ex", (1, 1), A)]);
        assert_eq!(checks.paths, vec![link]);
        assert_eq!(checks.problems, vec![]);
        assert_eq!(checks.sound, vec![0]);
    }

    #[test]
    fn many_entries_in_a_long_file() {
        let tmp = TestDir::new();
        let content: String = (1..=2000).map(|n| format!("line {n}\n")).collect();
        tmp.file("lib/long.ex", &content);
        let entries: Vec<Entry> = (1..=2000u32)
            .map(|n| entry("lib/long.ex", (n, n), &hash_of(&content, (n, n))))
            .collect();
        assert_sound(&tmp.path(""), &entries);
    }
}

mod stale {
    use super::*;

    #[test]
    fn content_changed() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "changed\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 1), A),
            Stale { entry: 0 },
        );
    }

    #[test]
    fn one_line_of_the_range_changed() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\nchanged\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 2), A_B),
            Stale { entry: 0 },
        );
    }

    #[test]
    fn block_moved_down() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "new\na\nb\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 2), A_B),
            Stale { entry: 0 },
        );
    }

    #[test]
    fn indentation_changed() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "  a\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 1), A),
            Stale { entry: 0 },
        );
    }

    #[test]
    fn range_grown_by_a_blank_line() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n\nb\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 2), A_B),
            Stale { entry: 0 },
        );
    }

    #[test]
    fn hash_of_another_block_of_the_file() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 1), BLANK),
            Stale { entry: 0 },
        );
    }

    #[test]
    fn stale_entry_keeps_its_path() {
        let tmp = TestDir::new();
        let file = tmp.file("lib/a.ex", "changed\n");
        let checks = check(&tmp.path(""), &[entry("lib/a.ex", (1, 1), A)]);
        assert_eq!(checks.paths, vec![file]);
    }

    #[test]
    fn only_the_stale_entries_of_a_file_are_reported() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\nchanged\na\n");
        let checks = check(
            &tmp.path(""),
            &[
                entry("lib/a.ex", (1, 1), A),
                entry("lib/a.ex", (2, 2), A),
                entry("lib/a.ex", (3, 3), A),
            ],
        );
        assert_eq!(checks.problems, vec![Stale { entry: 1 }]);
        assert_eq!(checks.sound, vec![0, 2]);
    }
}

mod past_end_of_file {
    use super::*;

    #[test]
    fn range_starting_after_the_last_line() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (2, 2), A),
            PastEndOfFile {
                entry: 0,
                file_lines: 1,
            },
        );
    }

    #[test]
    fn range_ending_after_the_last_line() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\nb\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (2, 3), A_B),
            PastEndOfFile {
                entry: 0,
                file_lines: 2,
            },
        );
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 3), A_B),
            PastEndOfFile {
                entry: 0,
                file_lines: 2,
            },
        );
    }

    #[test]
    fn range_ending_on_the_last_line_is_inside() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "x\na\nb\n");
        assert_sound(&tmp.path(""), &[entry("lib/a.ex", (2, 3), A_B)]);
        tmp.file("lib/b.ex", "x\na\nb");
        assert_sound(&tmp.path(""), &[entry("lib/b.ex", (2, 3), A_B)]);
    }

    #[test]
    fn final_newline_does_not_add_a_line() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (2, 2), BLANK),
            PastEndOfFile {
                entry: 0,
                file_lines: 1,
            },
        );
    }

    #[test]
    fn empty_file() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 1), BLANK),
            PastEndOfFile {
                entry: 0,
                file_lines: 0,
            },
        );
    }

    #[test]
    fn file_holding_only_a_bom() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", b"\xEF\xBB\xBF");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 1), BLANK),
            PastEndOfFile {
                entry: 0,
                file_lines: 0,
            },
        );
    }

    #[test]
    fn largest_range() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\nb\nc\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, u32::MAX), A),
            PastEndOfFile {
                entry: 0,
                file_lines: 3,
            },
        );
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (u32::MAX, u32::MAX), A),
            PastEndOfFile {
                entry: 0,
                file_lines: 3,
            },
        );
    }

    #[test]
    fn file_that_shrank_below_the_block() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 2), A_B),
            PastEndOfFile {
                entry: 0,
                file_lines: 1,
            },
        );
    }
}

mod missing_file {
    use super::*;

    #[test]
    fn no_file_at_the_path() {
        let tmp = TestDir::new();
        tmp.file("lib/b.ex", "a\n");
        let checks = check(&tmp.path(""), &[entry("lib/a.ex", (1, 1), A)]);
        assert_eq!(checks.paths, vec![tmp.path("lib/a.ex")]);
        assert_eq!(checks.problems, vec![MissingFile { entry: 0 }]);
        assert_eq!(checks.sound, Vec::<usize>::new());
    }

    #[test]
    fn no_directory_at_the_path() {
        let tmp = TestDir::new();
        assert_one_problem(
            &tmp.path(""),
            entry("lib/deep/a.ex", (1, 1), A),
            MissingFile { entry: 0 },
        );
    }

    #[test]
    fn file_in_the_place_of_a_directory() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex/b.ex", (1, 1), A),
            MissingFile { entry: 0 },
        );
    }

    #[test]
    fn broken_symlink() {
        let tmp = TestDir::new();
        tmp.dir("lib");
        symlink(tmp.path("gone.ex"), tmp.path("lib/a.ex")).expect("creating a symlink");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 1), A),
            MissingFile { entry: 0 },
        );
    }

    #[test]
    fn name_differing_by_case() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        tmp.file("lib/B.ex", "a\n");
        let checks = check(
            &tmp.path(""),
            &[entry("lib/a.ex", (1, 1), A), entry("lib/b.ex", (1, 1), A)],
        );
        if std::fs::metadata(tmp.path("lib/b.ex")).is_ok() {
            // Case-insensitive filesystem: nothing to check.
            return;
        }
        assert_eq!(checks.problems, vec![MissingFile { entry: 1 }]);
        assert_eq!(checks.sound, vec![0]);
    }
}

mod not_a_file {
    use super::*;

    #[test]
    fn directory() {
        let tmp = TestDir::new();
        tmp.dir("lib");
        assert_one_problem(
            &tmp.path(""),
            entry("lib", (1, 1), A),
            NotAFile { entry: 0 },
        );
    }

    #[test]
    fn symlink_to_a_directory() {
        let tmp = TestDir::new();
        let target = tmp.dir("real");
        symlink(&target, tmp.path("lib")).expect("creating a symlink");
        assert_one_problem(
            &tmp.path(""),
            entry("lib", (1, 1), A),
            NotAFile { entry: 0 },
        );
    }

    #[test]
    fn trailing_slash_on_a_directory() {
        let tmp = TestDir::new();
        tmp.dir("lib");
        let checks = check(&tmp.path(""), &[entry("lib/", (1, 1), A)]);
        assert_eq!(checks.paths, vec![format!("{}/", tmp.path("lib"))]);
        assert_eq!(checks.problems, vec![NotAFile { entry: 0 }]);
        assert_eq!(checks.sound, Vec::<usize>::new());
    }

    #[test]
    fn trailing_slash_on_a_file() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex/", (1, 1), A),
            NotAFile { entry: 0 },
        );
    }

    #[test]
    fn trailing_slash_on_nothing() {
        let tmp = TestDir::new();
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex/", (1, 1), A),
            NotAFile { entry: 0 },
        );
    }
}

mod outside_root {
    use super::*;

    #[test]
    fn file_above_the_root() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        let file = tmp.file("a.ex", "a\n");
        let checks = check(&tmp.path("proj"), &[entry("../a.ex", (1, 1), A)]);
        assert_eq!(checks.paths, vec![file]);
        assert_eq!(checks.problems, vec![OutsideRoot { entry: 0 }]);
        assert_eq!(checks.sound, Vec::<usize>::new());
    }

    #[test]
    fn file_in_another_tree() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        tmp.file("other/a.ex", "a\n");
        assert_one_problem(
            &tmp.path("proj"),
            entry("../other/a.ex", (1, 1), A),
            OutsideRoot { entry: 0 },
        );
        assert_one_problem(
            &tmp.path("proj"),
            entry("lib/../../other/a.ex", (1, 1), A),
            OutsideRoot { entry: 0 },
        );
    }

    #[test]
    fn absolute_path_outside_the_root() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        let file = tmp.file("other/a.ex", "a\n");
        assert_one_problem(
            &tmp.path("proj"),
            entry(&file, (1, 1), A),
            OutsideRoot { entry: 0 },
        );
    }

    #[test]
    fn directory_whose_name_starts_like_the_root() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        tmp.file("proj2/a.ex", "a\n");
        assert_one_problem(
            &tmp.path("proj"),
            entry("../proj2/a.ex", (1, 1), A),
            OutsideRoot { entry: 0 },
        );
    }

    #[test]
    fn the_root_itself() {
        let tmp = TestDir::new();
        tmp.dir("proj/lib");
        assert_one_problem(
            &tmp.path("proj"),
            entry(".", (1, 1), A),
            OutsideRoot { entry: 0 },
        );
        assert_one_problem(
            &tmp.path("proj"),
            entry("lib/..", (1, 1), A),
            OutsideRoot { entry: 0 },
        );
        assert_one_problem(
            &tmp.path("proj"),
            entry("./", (1, 1), A),
            OutsideRoot { entry: 0 },
        );
    }

    #[test]
    fn path_leaving_and_coming_back_is_inside() {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "a\n");
        assert_sound(&tmp.path("proj"), &[entry("../proj/lib/a.ex", (1, 1), A)]);
    }

    #[test]
    fn outside_is_reported_whatever_is_at_the_path() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        tmp.dir("other/dir");
        tmp.file("other/stale.ex", "changed\n");
        let checks = check(
            &tmp.path("proj"),
            &[
                entry("../other/missing.ex", (1, 1), A),
                entry("../other/dir", (1, 1), A),
                entry("../other/dir/", (1, 1), A),
                entry("../other/stale.ex", (5, 9), A),
            ],
        );
        assert_eq!(
            checks.problems,
            vec![
                OutsideRoot { entry: 0 },
                OutsideRoot { entry: 1 },
                OutsideRoot { entry: 2 },
                OutsideRoot { entry: 3 },
            ]
        );
        assert_eq!(checks.sound, Vec::<usize>::new());
    }

    #[test]
    fn file_outside_the_root_is_not_read() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        let file = tmp.file("other/a.ex", "a\n");
        let _locked = Locked::new(&file);
        assert_one_problem(
            &tmp.path("proj"),
            entry("../other/a.ex", (1, 1), A),
            OutsideRoot { entry: 0 },
        );
    }
}

mod overlaps {
    use super::*;

    const FILE: &str = "l1\nl2\nl3\nl4\nl5\nl6\nl7\nl8\nl9\nl10\n";

    fn sound(path: &str, range: (u32, u32)) -> Entry {
        entry(path, range, &hash_of(FILE, range))
    }

    fn assert_overlaps(entries: &[Entry], expected: &[(usize, usize)]) {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", FILE);
        tmp.file("lib/b.ex", FILE);
        let checks = check(&tmp.path(""), entries);
        let expected: Vec<EntryProblem> = expected
            .iter()
            .map(|&(first, second)| Overlap { first, second })
            .collect();
        assert_eq!(checks.problems, expected);
        assert_eq!(checks.sound, (0..entries.len()).collect::<Vec<usize>>());
    }

    #[test]
    fn identical_entries() {
        assert_overlaps(
            &[sound("lib/a.ex", (2, 4)), sound("lib/a.ex", (2, 4))],
            &[(0, 1)],
        );
        assert_overlaps(
            &[sound("lib/a.ex", (3, 3)), sound("lib/a.ex", (3, 3))],
            &[(0, 1)],
        );
    }

    #[test]
    fn ranges_sharing_some_lines() {
        assert_overlaps(
            &[sound("lib/a.ex", (1, 5)), sound("lib/a.ex", (4, 8))],
            &[(0, 1)],
        );
    }

    #[test]
    fn ranges_sharing_one_line() {
        assert_overlaps(
            &[sound("lib/a.ex", (1, 3)), sound("lib/a.ex", (3, 5))],
            &[(0, 1)],
        );
    }

    #[test]
    fn range_containing_another() {
        assert_overlaps(
            &[sound("lib/a.ex", (1, 10)), sound("lib/a.ex", (4, 6))],
            &[(0, 1)],
        );
        assert_overlaps(
            &[sound("lib/a.ex", (4, 4)), sound("lib/a.ex", (1, 10))],
            &[(0, 1)],
        );
        assert_overlaps(
            &[sound("lib/a.ex", (1, 4)), sound("lib/a.ex", (1, 1))],
            &[(0, 1)],
        );
        assert_overlaps(
            &[sound("lib/a.ex", (1, 4)), sound("lib/a.ex", (4, 4))],
            &[(0, 1)],
        );
    }

    #[test]
    fn adjacent_ranges_do_not_overlap() {
        assert_overlaps(
            &[
                sound("lib/a.ex", (1, 3)),
                sound("lib/a.ex", (4, 6)),
                sound("lib/a.ex", (7, 7)),
                sound("lib/a.ex", (8, 10)),
            ],
            &[],
        );
    }

    #[test]
    fn same_ranges_in_different_files_do_not_overlap() {
        assert_overlaps(&[sound("lib/a.ex", (2, 4)), sound("lib/b.ex", (2, 4))], &[]);
    }

    #[test]
    fn overlap_is_found_whatever_the_order_of_the_entries() {
        assert_overlaps(
            &[sound("lib/a.ex", (5, 8)), sound("lib/a.ex", (1, 6))],
            &[(0, 1)],
        );
        assert_overlaps(
            &[
                sound("lib/a.ex", (9, 10)),
                sound("lib/b.ex", (1, 2)),
                sound("lib/a.ex", (1, 2)),
                sound("lib/a.ex", (10, 10)),
            ],
            &[(0, 3)],
        );
    }

    #[test]
    fn three_identical_entries_give_three_pairs() {
        assert_overlaps(
            &[
                sound("lib/a.ex", (2, 4)),
                sound("lib/a.ex", (2, 4)),
                sound("lib/a.ex", (2, 4)),
            ],
            &[(0, 1), (0, 2), (1, 2)],
        );
    }

    #[test]
    fn chain_of_overlaps_only_pairs_the_ranges_that_touch() {
        assert_overlaps(
            &[
                sound("lib/a.ex", (1, 3)),
                sound("lib/a.ex", (3, 6)),
                sound("lib/a.ex", (6, 9)),
            ],
            &[(0, 1), (1, 2)],
        );
    }

    #[test]
    fn pairs_are_ordered_by_first_then_second_entry() {
        assert_overlaps(
            &[
                sound("lib/a.ex", (1, 10)),
                sound("lib/b.ex", (1, 10)),
                sound("lib/a.ex", (9, 9)),
                sound("lib/b.ex", (2, 3)),
                sound("lib/a.ex", (1, 2)),
                sound("lib/b.ex", (3, 4)),
            ],
            &[(0, 2), (0, 4), (1, 3), (1, 5), (3, 5)],
        );
    }

    #[test]
    fn two_spellings_of_a_file_overlap() {
        assert_overlaps(
            &[
                sound("./lib/a.ex", (1, 3)),
                sound("lib/a.ex", (2, 2)),
                sound("lib/../lib/a.ex", (3, 4)),
            ],
            &[(0, 1), (0, 2)],
        );
    }

    #[test]
    fn overlapping_entries_that_are_not_sound() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        tmp.file("proj/lib/a.ex", FILE);
        tmp.file("outside.ex", FILE);
        let checks = check(
            &tmp.path("proj"),
            &[
                entry("lib/a.ex", (1, 3), OTHER),
                sound("lib/a.ex", (2, 2)),
                entry("lib/gone.ex", (1, 3), A),
                entry("lib/gone.ex", (3, 5), A),
                entry("../outside.ex", (1, 1), A),
                entry("../outside.ex", (1, 1), A),
                entry("lib/a.ex", (10, 12), A),
                sound("lib/a.ex", (10, 10)),
            ],
        );
        assert_eq!(
            checks.problems,
            vec![
                Stale { entry: 0 },
                Overlap {
                    first: 0,
                    second: 1
                },
                MissingFile { entry: 2 },
                Overlap {
                    first: 2,
                    second: 3
                },
                MissingFile { entry: 3 },
                OutsideRoot { entry: 4 },
                Overlap {
                    first: 4,
                    second: 5
                },
                OutsideRoot { entry: 5 },
                PastEndOfFile {
                    entry: 6,
                    file_lines: 10
                },
                Overlap {
                    first: 6,
                    second: 7
                },
            ]
        );
        assert_eq!(checks.sound, vec![1, 7]);
    }

    #[test]
    fn many_entries_without_overlap() {
        let tmp = TestDir::new();
        let content: String = (1..=4000).map(|n| format!("line {n}\n")).collect();
        tmp.file("lib/long.ex", &content);
        let entries: Vec<Entry> = (0..2000u32)
            .map(|n| {
                let range = (2 * n + 1, 2 * n + 2);
                entry("lib/long.ex", range, &hash_of(&content, range))
            })
            .collect();
        assert_sound(&tmp.path(""), &entries);
    }
}

mod order {
    use super::*;

    #[test]
    fn problems_follow_the_order_of_the_entries() {
        let tmp = TestDir::new();
        tmp.dir("proj/lib/dir");
        tmp.file("proj/lib/a.ex", "a\nb\nchanged\n");
        tmp.file("outside.ex", "a\n");
        let checks = check(
            &tmp.path("proj"),
            &[
                entry("lib/a.ex", (3, 3), A),
                entry("lib/a.ex", (1, 2), A_B),
                entry("lib/gone.ex", (1, 1), A),
                entry("../outside.ex", (1, 1), A),
                entry("lib/a.ex", (4, 4), A),
                entry("lib/dir", (1, 1), A),
                entry("lib/a.ex", (1, 1), A),
            ],
        );
        assert_eq!(
            checks.problems,
            vec![
                Stale { entry: 0 },
                Overlap {
                    first: 1,
                    second: 6
                },
                MissingFile { entry: 2 },
                OutsideRoot { entry: 3 },
                PastEndOfFile {
                    entry: 4,
                    file_lines: 3
                },
                NotAFile { entry: 5 },
            ]
        );
        assert_eq!(checks.sound, vec![1, 6]);
        assert_eq!(
            checks.paths,
            vec![
                tmp.path("proj/lib/a.ex"),
                tmp.path("proj/lib/a.ex"),
                tmp.path("proj/lib/gone.ex"),
                tmp.path("outside.ex"),
                tmp.path("proj/lib/a.ex"),
                tmp.path("proj/lib/dir"),
                tmp.path("proj/lib/a.ex"),
            ]
        );
    }

    #[test]
    fn past_the_end_is_reported_rather_than_stale() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "changed\n");
        assert_one_problem(
            &tmp.path(""),
            entry("lib/a.ex", (1, 2), OTHER),
            PastEndOfFile {
                entry: 0,
                file_lines: 1,
            },
        );
    }

    #[test]
    fn same_result_on_every_run() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\nb\n");
        let entries = [
            entry("lib/a.ex", (1, 2), A_B),
            entry("lib/a.ex", (2, 2), OTHER),
            entry("lib/gone.ex", (1, 1), A),
        ];
        let first = check(&tmp.path(""), &entries);
        let second = check(&tmp.path(""), &entries);
        assert_eq!(first, second);
    }
}

mod unreadable {
    use super::*;

    fn assert_unreadable(root: &str, entries: &[Entry], probe: &str, expected_path: &str) {
        let result = check_entries(root, entries);
        if std::fs::read(probe).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match result {
            Err(EntryCheckError::Unreadable { path, source }) => {
                assert_eq!(path, expected_path);
                assert_eq!(source.kind(), std::io::ErrorKind::PermissionDenied);
            }
            other => panic!("expected a permission error, got {other:?}"),
        }
    }

    #[test]
    fn file_without_read_permission_is_an_error() {
        let tmp = TestDir::new();
        let file = tmp.file("lib/a.ex", "a\n");
        let _locked = Locked::new(&file);
        assert_unreadable(&tmp.path(""), &[entry("lib/a.ex", (1, 1), A)], &file, &file);
    }

    #[test]
    fn directory_without_permission_is_an_error() {
        let tmp = TestDir::new();
        let file = tmp.file("lib/a.ex", "a\n");
        let _locked = Locked::new(&tmp.path("lib"));
        assert_unreadable(&tmp.path(""), &[entry("lib/a.ex", (1, 1), A)], &file, &file);
    }

    #[test]
    fn error_interrupts_the_check_of_the_other_entries() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "changed\n");
        let file = tmp.file("lib/b.ex", "a\n");
        tmp.file("lib/c.ex", "a\n");
        let _locked = Locked::new(&file);
        assert_unreadable(
            &tmp.path(""),
            &[
                entry("lib/a.ex", (1, 1), A),
                entry("lib/b.ex", (1, 1), A),
                entry("lib/c.ex", (1, 1), A),
            ],
            &file,
            &file,
        );
    }

    #[test]
    fn first_unreadable_file_is_the_one_reported() {
        let tmp = TestDir::new();
        let first = tmp.file("lib/a.ex", "a\n");
        let second = tmp.file("lib/b.ex", "a\n");
        let _locked_first = Locked::new(&first);
        let _locked_second = Locked::new(&second);
        assert_unreadable(
            &tmp.path(""),
            &[entry("lib/b.ex", (1, 1), A), entry("lib/a.ex", (1, 1), A)],
            &second,
            &second,
        );
    }
}
