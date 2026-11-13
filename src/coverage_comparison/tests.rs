use super::CoverageProblem::{ExcusedCovered, NothingToExcuse, Uncovered};
use super::*;

const A: &str = "/proj/lib/a.ex";
const B: &str = "/proj/lib/b.ex";

// Builds a coverage from one pattern per file. Each character is a line, starting
// at line 1: `c` is covered, `u` is uncovered, `.` is not instrumented.
fn coverage(files: &[(&str, &str)]) -> Coverage {
    let mut coverage = Coverage::new();
    for &(path, pattern) in files {
        for (index, state) in pattern.chars().enumerate() {
            let line = index as u32 + 1;
            let hit = match state {
                'c' => true,
                'u' => false,
                '.' => continue,
                other => panic!("unknown line state {other:?} in {pattern:?}"),
            };
            coverage
                .record(path, line, hit)
                .expect("recording a line of the pattern");
        }
    }
    coverage
}

fn excused(entry: usize, path: &str, range: (u32, u32)) -> ExcusedRange {
    ExcusedRange {
        entry,
        path: path.to_string(),
        range,
    }
}

fn uncovered(path: &str, range: (u32, u32)) -> CoverageProblem {
    Uncovered {
        path: path.to_string(),
        range,
    }
}

fn problems(files: &[(&str, &str)], excused: &[ExcusedRange]) -> Vec<CoverageProblem> {
    compare(&coverage(files), excused).problems
}

fn counts(files: &[(&str, &str)], excused: &[ExcusedRange]) -> (usize, usize, usize) {
    let comparison = compare(&coverage(files), excused);
    (comparison.covered, comparison.excused, comparison.unexcused)
}

mod uncovered_blocks {
    use super::*;

    #[test]
    fn empty_coverage_has_no_problems() {
        let comparison = compare(&Coverage::new(), &[]);
        assert_eq!(comparison.problems, vec![]);
        assert_eq!(
            (comparison.covered, comparison.excused, comparison.unexcused),
            (0, 0, 0)
        );
    }

    #[test]
    fn covered_file_has_no_problems() {
        assert_eq!(problems(&[(A, "ccc")], &[]), vec![]);
        assert_eq!(problems(&[(A, "c..c.c")], &[]), vec![]);
    }

    #[test]
    fn single_uncovered_line() {
        assert_eq!(problems(&[(A, "cuc")], &[]), vec![uncovered(A, (2, 2))]);
    }

    #[test]
    fn consecutive_uncovered_lines_are_one_block() {
        assert_eq!(problems(&[(A, "cuuuc")], &[]), vec![uncovered(A, (2, 4))]);
    }

    #[test]
    fn lines_not_instrumented_do_not_break_a_block() {
        assert_eq!(problems(&[(A, "cu.uc")], &[]), vec![uncovered(A, (2, 4))]);
        assert_eq!(
            problems(&[(A, "cu.u...uuc")], &[]),
            vec![uncovered(A, (2, 9))]
        );
    }

    #[test]
    fn block_starts_and_ends_on_an_uncovered_line() {
        assert_eq!(
            problems(&[(A, "..u.u..c")], &[]),
            vec![uncovered(A, (3, 5))]
        );
        assert_eq!(problems(&[(A, "c..uu..")], &[]), vec![uncovered(A, (4, 5))]);
        assert_eq!(problems(&[(A, "...u...")], &[]), vec![uncovered(A, (4, 4))]);
    }

    #[test]
    fn covered_line_breaks_a_block() {
        assert_eq!(
            problems(&[(A, "ucu")], &[]),
            vec![uncovered(A, (1, 1)), uncovered(A, (3, 3))]
        );
        assert_eq!(
            problems(&[(A, "uu.c.uu")], &[]),
            vec![uncovered(A, (1, 2)), uncovered(A, (6, 7))]
        );
    }

    #[test]
    fn several_blocks_in_a_file() {
        assert_eq!(
            problems(&[(A, "uuc.u.ucc..uuuc.u")], &[]),
            vec![
                uncovered(A, (1, 2)),
                uncovered(A, (5, 7)),
                uncovered(A, (12, 14)),
                uncovered(A, (17, 17)),
            ]
        );
    }

    #[test]
    fn whole_file_uncovered() {
        assert_eq!(problems(&[(A, "uuu")], &[]), vec![uncovered(A, (1, 3))]);
        assert_eq!(problems(&[(A, "u")], &[]), vec![uncovered(A, (1, 1))]);
    }

    #[test]
    fn distant_uncovered_lines_with_nothing_between_are_one_block() {
        let mut coverage = Coverage::new();
        coverage.record(A, 10, false).expect("recording a line");
        coverage
            .record(A, 1_000_000, false)
            .expect("recording a line");
        assert_eq!(
            compare(&coverage, &[]).problems,
            vec![uncovered(A, (10, 1_000_000))]
        );
    }

    #[test]
    fn largest_line_numbers() {
        let mut coverage = Coverage::new();
        coverage
            .record(A, u32::MAX - 2, true)
            .expect("recording a line");
        coverage
            .record(A, u32::MAX - 1, false)
            .expect("recording a line");
        coverage
            .record(A, u32::MAX, false)
            .expect("recording a line");
        assert_eq!(
            compare(&coverage, &[]).problems,
            vec![uncovered(A, (u32::MAX - 1, u32::MAX))]
        );
    }

    #[test]
    fn blocks_do_not_join_across_files() {
        assert_eq!(
            problems(&[(A, "cuu"), (B, "uuc")], &[]),
            vec![uncovered(A, (2, 3)), uncovered(B, (1, 2))]
        );
    }

    #[test]
    fn files_are_reported_in_path_order() {
        assert_eq!(
            problems(
                &[
                    ("/proj/test/z.ex", "u"),
                    ("/proj/lib/b.ex", "cu"),
                    ("/proj/lib/a.ex", "ccu"),
                    ("/proj/lib/a/c.ex", "u"),
                    ("/proj/a.ex", "uu"),
                ],
                &[]
            ),
            vec![
                uncovered("/proj/a.ex", (1, 2)),
                uncovered("/proj/lib/a.ex", (3, 3)),
                uncovered("/proj/lib/a/c.ex", (1, 1)),
                uncovered("/proj/lib/b.ex", (2, 2)),
                uncovered("/proj/test/z.ex", (1, 1)),
            ]
        );
    }

    #[test]
    fn path_with_spaces_and_unicode() {
        let path = "/my proj/été/日本 file.ex";
        assert_eq!(
            problems(&[(path, "cu")], &[]),
            vec![uncovered(path, (2, 2))]
        );
    }
}

mod excused_blocks {
    use super::*;

    #[test]
    fn entry_on_the_whole_block_leaves_no_problem() {
        assert_eq!(problems(&[(A, "cuuuc")], &[excused(0, A, (2, 4))]), vec![]);
        assert_eq!(problems(&[(A, "cuc")], &[excused(0, A, (2, 2))]), vec![]);
        assert_eq!(problems(&[(A, "uu")], &[excused(0, A, (1, 2))]), vec![]);
    }

    #[test]
    fn entry_may_include_lines_not_instrumented() {
        assert_eq!(
            problems(&[(A, "c.u.u.c")], &[excused(0, A, (2, 6))]),
            vec![]
        );
        assert_eq!(problems(&[(A, "c.u...")], &[excused(0, A, (2, 6))]), vec![]);
        assert_eq!(problems(&[(A, "..u")], &[excused(0, A, (1, 9))]), vec![]);
    }

    #[test]
    fn entry_on_the_start_of_a_block() {
        assert_eq!(
            problems(&[(A, "uuuuu")], &[excused(0, A, (1, 2))]),
            vec![uncovered(A, (3, 5))]
        );
    }

    #[test]
    fn entry_on_the_end_of_a_block() {
        assert_eq!(
            problems(&[(A, "uuuuu")], &[excused(0, A, (4, 5))]),
            vec![uncovered(A, (1, 3))]
        );
    }

    #[test]
    fn entry_in_the_middle_of_a_block_splits_it() {
        assert_eq!(
            problems(&[(A, "uuuuu")], &[excused(0, A, (3, 4))]),
            vec![uncovered(A, (1, 2)), uncovered(A, (5, 5))]
        );
        assert_eq!(
            problems(&[(A, "uuu")], &[excused(0, A, (2, 2))]),
            vec![uncovered(A, (1, 1)), uncovered(A, (3, 3))]
        );
    }

    #[test]
    fn remaining_block_is_trimmed_to_its_uncovered_lines() {
        assert_eq!(
            problems(&[(A, "u.u.u")], &[excused(0, A, (3, 3))]),
            vec![uncovered(A, (1, 1)), uncovered(A, (5, 5))]
        );
        assert_eq!(
            problems(&[(A, "u..uu..u")], &[excused(0, A, (4, 5))]),
            vec![uncovered(A, (1, 1)), uncovered(A, (8, 8))]
        );
    }

    #[test]
    fn several_entries_in_one_block() {
        assert_eq!(
            problems(
                &[(A, "uuuuuuuuu")],
                &[excused(0, A, (2, 3)), excused(1, A, (6, 6))]
            ),
            vec![
                uncovered(A, (1, 1)),
                uncovered(A, (4, 5)),
                uncovered(A, (7, 9)),
            ]
        );
    }

    #[test]
    fn adjacent_entries_excuse_a_block_together() {
        assert_eq!(
            problems(
                &[(A, "cuuuuc")],
                &[excused(0, A, (2, 3)), excused(1, A, (4, 5))]
            ),
            vec![]
        );
    }

    #[test]
    fn overlapping_entries_excuse_their_union() {
        assert_eq!(
            problems(
                &[(A, "uuuuu")],
                &[excused(0, A, (1, 3)), excused(1, A, (2, 4))]
            ),
            vec![uncovered(A, (5, 5))]
        );
        assert_eq!(
            problems(
                &[(A, "uuuu")],
                &[excused(0, A, (1, 4)), excused(1, A, (2, 3))]
            ),
            vec![]
        );
    }

    #[test]
    fn entries_are_taken_in_any_order() {
        assert_eq!(
            problems(
                &[(A, "uuuuuu"), (B, "uu")],
                &[
                    excused(0, A, (5, 6)),
                    excused(1, B, (1, 2)),
                    excused(2, A, (1, 2)),
                ]
            ),
            vec![uncovered(A, (3, 4))]
        );
    }

    #[test]
    fn entry_only_excuses_its_own_file() {
        assert_eq!(
            problems(&[(A, "uu"), (B, "uu")], &[excused(0, A, (1, 2))]),
            vec![uncovered(B, (1, 2))]
        );
    }

    #[test]
    fn largest_range_excuses_the_whole_file() {
        assert_eq!(
            problems(&[(A, "u.uu..u")], &[excused(0, A, (1, u32::MAX))]),
            vec![]
        );
    }

    #[test]
    fn paths_are_compared_as_given() {
        assert_eq!(
            problems(&[(A, "uu")], &[excused(0, "/proj/./lib/a.ex", (1, 2))]),
            vec![NothingToExcuse { entry: 0 }, uncovered(A, (1, 2))]
        );
        assert_eq!(
            problems(&[(A, "uu")], &[excused(0, "/proj/lib/A.ex", (1, 2))]),
            vec![NothingToExcuse { entry: 0 }, uncovered(A, (1, 2))]
        );
    }
}

mod excused_covered {
    use super::*;

    #[test]
    fn entry_holding_a_covered_line() {
        assert_eq!(
            problems(&[(A, "cuu")], &[excused(0, A, (1, 3))]),
            vec![ExcusedCovered {
                entry: 0,
                covered: vec![1]
            }]
        );
    }

    #[test]
    fn every_covered_line_of_the_range_is_listed_in_order() {
        assert_eq!(
            problems(&[(A, "ccucu.c.c")], &[excused(0, A, (2, 7))]),
            vec![ExcusedCovered {
                entry: 0,
                covered: vec![2, 4, 7]
            }]
        );
    }

    #[test]
    fn entry_whose_lines_are_all_covered() {
        assert_eq!(
            problems(&[(A, "ccc")], &[excused(0, A, (1, 3))]),
            vec![ExcusedCovered {
                entry: 0,
                covered: vec![1, 2, 3]
            }]
        );
        assert_eq!(
            problems(&[(A, "ucu")], &[excused(0, A, (2, 2))]),
            vec![
                uncovered(A, (1, 1)),
                ExcusedCovered {
                    entry: 0,
                    covered: vec![2]
                },
                uncovered(A, (3, 3)),
            ]
        );
    }

    #[test]
    fn covered_lines_among_lines_not_instrumented() {
        assert_eq!(
            problems(&[(A, "..c..")], &[excused(0, A, (1, 5))]),
            vec![ExcusedCovered {
                entry: 0,
                covered: vec![3]
            }]
        );
    }

    #[test]
    fn entry_with_a_covered_line_still_excuses_its_uncovered_lines() {
        assert_eq!(
            problems(&[(A, "uucuu")], &[excused(0, A, (2, 4))]),
            vec![
                uncovered(A, (1, 1)),
                ExcusedCovered {
                    entry: 0,
                    covered: vec![3]
                },
                uncovered(A, (5, 5)),
            ]
        );
    }

    #[test]
    fn each_entry_holding_a_covered_line_is_reported() {
        assert_eq!(
            problems(
                &[(A, "ucu")],
                &[
                    excused(0, A, (1, 2)),
                    excused(1, A, (2, 3)),
                    excused(2, A, (2, 2)),
                ]
            ),
            vec![
                ExcusedCovered {
                    entry: 0,
                    covered: vec![2]
                },
                ExcusedCovered {
                    entry: 1,
                    covered: vec![2]
                },
                ExcusedCovered {
                    entry: 2,
                    covered: vec![2]
                },
            ]
        );
    }

    #[test]
    fn covered_lines_outside_the_range_are_not_listed() {
        assert_eq!(
            problems(&[(A, "ccucc")], &[excused(0, A, (2, 4))]),
            vec![ExcusedCovered {
                entry: 0,
                covered: vec![2, 4]
            }]
        );
        assert_eq!(problems(&[(A, "ccucc")], &[excused(0, A, (3, 3))]), vec![]);
    }

    #[test]
    fn covered_lines_of_another_file_are_not_listed() {
        assert_eq!(
            problems(&[(A, "uu"), (B, "cc")], &[excused(0, A, (1, 2))]),
            vec![]
        );
    }
}

mod nothing_to_excuse {
    use super::*;

    #[test]
    fn range_of_lines_not_instrumented() {
        assert_eq!(
            problems(&[(A, "c...c")], &[excused(0, A, (2, 4))]),
            vec![NothingToExcuse { entry: 0 }]
        );
        assert_eq!(
            problems(&[(A, "c.c")], &[excused(0, A, (2, 2))]),
            vec![NothingToExcuse { entry: 0 }]
        );
    }

    #[test]
    fn range_after_the_last_instrumented_line() {
        assert_eq!(
            problems(&[(A, "cc")], &[excused(0, A, (3, 9))]),
            vec![NothingToExcuse { entry: 0 }]
        );
    }

    #[test]
    fn file_absent_from_the_coverage() {
        assert_eq!(
            problems(&[(A, "cc")], &[excused(0, B, (1, 2))]),
            vec![NothingToExcuse { entry: 0 }]
        );
        assert_eq!(
            compare(&Coverage::new(), &[excused(0, A, (1, 2))]).problems,
            vec![NothingToExcuse { entry: 0 }]
        );
    }

    #[test]
    fn range_between_two_uncovered_lines_splits_their_block() {
        assert_eq!(
            problems(&[(A, "u.u")], &[excused(0, A, (2, 2))]),
            vec![
                uncovered(A, (1, 1)),
                NothingToExcuse { entry: 0 },
                uncovered(A, (3, 3)),
            ]
        );
        assert_eq!(
            problems(&[(A, "u....u")], &[excused(0, A, (3, 4))]),
            vec![
                uncovered(A, (1, 1)),
                NothingToExcuse { entry: 0 },
                uncovered(A, (6, 6)),
            ]
        );
    }

    #[test]
    fn range_with_a_covered_line_is_reported_as_covered_instead() {
        assert_eq!(
            problems(&[(A, ".c.")], &[excused(0, A, (1, 3))]),
            vec![ExcusedCovered {
                entry: 0,
                covered: vec![2]
            }]
        );
    }

    #[test]
    fn range_next_to_an_uncovered_line_excuses_nothing() {
        assert_eq!(
            problems(&[(A, "u.")], &[excused(0, A, (2, 2))]),
            vec![uncovered(A, (1, 1)), NothingToExcuse { entry: 0 }]
        );
    }

    #[test]
    fn duplicate_entries_both_excuse_the_line() {
        assert_eq!(
            problems(
                &[(A, "cuc")],
                &[excused(0, A, (2, 2)), excused(1, A, (2, 2))]
            ),
            vec![]
        );
    }
}

mod order {
    use super::*;

    #[test]
    fn problems_of_a_file_follow_its_lines() {
        // 1:u 2:u 3:. 4:c 5:. 6:u 7:u 8:. 9:. 10:c 11:u
        assert_eq!(
            problems(
                &[(A, "uu.c.uu..cu")],
                &[
                    excused(0, A, (8, 9)),
                    excused(1, A, (6, 7)),
                    excused(2, A, (4, 4)),
                ]
            ),
            vec![
                uncovered(A, (1, 2)),
                ExcusedCovered {
                    entry: 2,
                    covered: vec![4]
                },
                NothingToExcuse { entry: 0 },
                uncovered(A, (11, 11)),
            ]
        );
    }

    #[test]
    fn files_come_first_then_lines() {
        assert_eq!(
            problems(
                &[(B, "u"), (A, "c")],
                &[excused(0, B, (50, 60)), excused(1, A, (1, 1))]
            ),
            vec![
                ExcusedCovered {
                    entry: 1,
                    covered: vec![1]
                },
                uncovered(B, (1, 1)),
                NothingToExcuse { entry: 0 },
            ]
        );
    }

    #[test]
    fn entries_on_files_absent_from_the_coverage_are_sorted_with_the_others() {
        assert_eq!(
            problems(
                &[("/proj/lib/m.ex", "u")],
                &[
                    excused(0, "/proj/lib/z.ex", (1, 1)),
                    excused(1, "/proj/lib/a.ex", (1, 1)),
                ]
            ),
            vec![
                NothingToExcuse { entry: 1 },
                uncovered("/proj/lib/m.ex", (1, 1)),
                NothingToExcuse { entry: 0 },
            ]
        );
    }

    #[test]
    fn entries_starting_on_the_same_line_follow_their_number() {
        assert_eq!(
            problems(
                &[(A, "ccc")],
                &[
                    excused(5, A, (1, 3)),
                    excused(2, A, (1, 1)),
                    excused(9, A, (1, 2)),
                ]
            ),
            vec![
                ExcusedCovered {
                    entry: 2,
                    covered: vec![1]
                },
                ExcusedCovered {
                    entry: 5,
                    covered: vec![1, 2, 3]
                },
                ExcusedCovered {
                    entry: 9,
                    covered: vec![1, 2]
                },
            ]
        );
    }

    #[test]
    fn entry_number_is_the_one_given() {
        assert_eq!(
            problems(&[(A, "c")], &[excused(42, A, (1, 1))]),
            vec![ExcusedCovered {
                entry: 42,
                covered: vec![1]
            }]
        );
        assert_eq!(
            problems(&[(A, "c")], &[excused(7, B, (1, 1))]),
            vec![NothingToExcuse { entry: 7 }]
        );
    }
}

mod counts {
    use super::*;

    #[test]
    fn covered_and_unexcused_lines() {
        assert_eq!(counts(&[(A, "ccuc.u")], &[]), (3, 0, 2));
    }

    #[test]
    fn lines_not_instrumented_are_not_counted() {
        assert_eq!(counts(&[(A, "......")], &[]), (0, 0, 0));
        assert_eq!(counts(&[(A, "..c..u..")], &[]), (1, 0, 1));
    }

    #[test]
    fn excused_lines_are_the_uncovered_lines_inside_an_entry() {
        assert_eq!(
            counts(&[(A, "cuu.uc")], &[excused(0, A, (2, 5))]),
            (2, 3, 0)
        );
        assert_eq!(counts(&[(A, "uuuuu")], &[excused(0, A, (2, 3))]), (0, 2, 3));
    }

    #[test]
    fn covered_line_inside_an_entry_stays_covered() {
        assert_eq!(counts(&[(A, "ucu")], &[excused(0, A, (1, 3))]), (1, 2, 0));
        assert_eq!(counts(&[(A, "ccc")], &[excused(0, A, (1, 3))]), (3, 0, 0));
    }

    #[test]
    fn line_excused_by_several_entries_is_counted_once() {
        assert_eq!(
            counts(
                &[(A, "uuuu")],
                &[
                    excused(0, A, (1, 3)),
                    excused(1, A, (2, 4)),
                    excused(2, A, (2, 2)),
                ]
            ),
            (0, 4, 0)
        );
    }

    #[test]
    fn entry_excusing_nothing_adds_nothing() {
        assert_eq!(counts(&[(A, "c.u")], &[excused(0, A, (2, 2))]), (1, 0, 1));
        assert_eq!(counts(&[(A, "cu")], &[excused(0, B, (1, 2))]), (1, 0, 1));
    }

    #[test]
    fn lines_of_every_file_are_added() {
        assert_eq!(
            counts(
                &[(A, "ccu"), (B, "uuc"), ("/proj/c.ex", "c")],
                &[excused(0, B, (1, 1))]
            ),
            (4, 1, 2)
        );
    }

    #[test]
    fn counts_add_up_to_the_instrumented_lines() {
        let files = [(A, "cu.uc..uucc.u"), (B, "..uu.c")];
        let (covered, excused_lines, unexcused) = counts(
            &files,
            &[
                excused(0, A, (2, 4)),
                excused(1, B, (1, 3)),
                excused(2, A, (9, 11)),
            ],
        );
        assert_eq!((covered, excused_lines, unexcused), (5, 4, 3));
    }
}

mod large_inputs {
    use super::*;

    #[test]
    fn long_file_with_many_blocks_and_entries() {
        // Every four lines are `uuc.`: 50 000 uncovered blocks of two lines.
        let pattern = "uuc.".repeat(50_000);
        let coverage = coverage(&[(A, pattern.as_str())]);
        let entries: Vec<ExcusedRange> = (0..2_000u32)
            .map(|n| excused(n as usize, A, (4 * n + 1, 4 * n + 2)))
            .collect();

        let comparison = compare(&coverage, &entries);
        assert_eq!(comparison.problems.len(), 48_000);
        assert_eq!(comparison.problems[0], uncovered(A, (8_001, 8_002)));
        assert_eq!(
            comparison.problems[47_999],
            uncovered(A, (199_997, 199_998))
        );
        assert_eq!(comparison.covered, 50_000);
        assert_eq!(comparison.excused, 4_000);
        assert_eq!(comparison.unexcused, 96_000);
    }

    #[test]
    fn many_files() {
        let paths: Vec<String> = (0..2_000)
            .map(|n| format!("/proj/lib/f{n:04}.ex"))
            .collect();
        let files: Vec<(&str, &str)> = paths.iter().map(|path| (path.as_str(), "cuu")).collect();
        let entries: Vec<ExcusedRange> = paths
            .iter()
            .enumerate()
            .filter(|(index, _)| index % 2 == 0)
            .map(|(index, path)| excused(index, path, (2, 3)))
            .collect();

        let comparison = compare(&coverage(&files), &entries);
        assert_eq!(comparison.problems.len(), 1_000);
        assert_eq!(
            comparison.problems[0],
            uncovered("/proj/lib/f0001.ex", (2, 3))
        );
        assert_eq!(
            comparison.problems[999],
            uncovered("/proj/lib/f1999.ex", (2, 3))
        );
        assert_eq!(
            (comparison.covered, comparison.excused, comparison.unexcused),
            (2_000, 2_000, 2_000)
        );
    }
}
