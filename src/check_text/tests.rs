use super::*;
use crate::check::CoverageProblemReport::{ExcusedCovered, NothingToExcuse, Uncovered};
use crate::check::{CoverageProblemReport, EntryProblemReport, EntryRef, LineCounts, OtherEntry};
use crate::exit_codes::Status;

const HEADER: &str = "excuse_file: test-excuses.txt\nreport: cover/lcov.info\nlines:\n  covered: 950\n  excused: 40\n  unexcused: 10\n";

fn response(
    entry_problems: Vec<EntryProblemReport>,
    coverage_problems: Vec<CoverageProblemReport>,
) -> CheckResponse {
    let status = if entry_problems.is_empty() && coverage_problems.is_empty() {
        Status::Ok
    } else {
        Status::ProblemsFound
    };
    CheckResponse {
        status,
        excuse_file: "test-excuses.txt".to_string(),
        report: "cover/lcov.info".to_string(),
        lines: LineCounts {
            covered: 950,
            excused: 40,
            unexcused: 10,
        },
        entry_problems,
        coverage_problems,
        max_entry_problems_shown: 5,
        max_coverage_problems_shown: 100,
    }
}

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

fn stale(line: u32, range: &str) -> EntryProblemReport {
    EntryProblemReport::Stale {
        entry: entry(line, range, "a reason"),
    }
}

fn uncovered(range: &str) -> CoverageProblemReport {
    Uncovered {
        range: range.to_string(),
        path: "unused/in/text.ex".to_string(),
        start: 1,
        end: 1,
    }
}

// The text after the header: the two lists of problems.
fn lists(response: &CheckResponse) -> String {
    let text = render_check(response);
    let status = if response.status == Status::Ok {
        "status: ok\n"
    } else {
        "status: problems_found\n"
    };
    let prefix = format!("{status}{HEADER}");
    let rest = match text.strip_prefix(&prefix) {
        Some(rest) => rest.to_string(),
        None => panic!("unexpected start of the text:\n{text}"),
    };
    if response.status == Status::Ok {
        rest
    } else {
        without_pointers(&rest)
    }
}

// The text without its pointers to `excuse explain`, whose form is checked here and whose
// content is checked in the `pointers` module.
fn without_pointers(text: &str) -> String {
    let (before, after) = text
        .rsplit_once("\nhow to fix ")
        .unwrap_or_else(|| panic!("no pointer to excuse explain: {text:?}"));
    let before = before
        .strip_suffix('\n')
        .unwrap_or_else(|| panic!("no blank line before the pointers: {text:?}"));
    let (heading, mut rest) = after
        .split_once(":\n")
        .unwrap_or_else(|| panic!("no heading: {text:?}"));
    let mut commands = 0;
    while let Some(line_rest) = rest.strip_prefix("  excuse explain check ") {
        let (_, next) = line_rest
            .split_once('\n')
            .unwrap_or_else(|| panic!("no newline after a pointer: {text:?}"));
        rest = next;
        commands += 1;
    }
    assert!(commands > 0, "no command after the heading: {text:?}");
    assert_eq!(rest, "", "text after the pointers: {text:?}");
    let expected = if commands == 1 { "it" } else { "them" };
    assert_eq!(heading, expected, "{text:?}");
    format!("{before}\n")
}

mod header {
    use super::*;

    #[test]
    fn response_without_problems() {
        assert_eq!(
            render_check(&response(vec![], vec![])),
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             report: cover/lcov.info\n\
             lines:\n\
             \x20 covered: 950\n\
             \x20 excused: 40\n\
             \x20 unexcused: 10\n\
             entry_problems: 0\n\
             coverage_problems: 0\n"
        );
    }

    #[test]
    fn status_with_problems() {
        let text = render_check(&response(vec![stale(12, "lib/a.ex:10-14")], vec![]));
        assert!(text.starts_with("status: problems_found\n"), "{text}");
    }

    #[test]
    fn paths_and_counts_are_those_of_the_response() {
        let mut response = response(vec![], vec![]);
        response.excuse_file = "../my excuses.txt".to_string();
        response.report = "../build été/lcov.info".to_string();
        response.lines = LineCounts {
            covered: 0,
            excused: 5_000_000_000,
            unexcused: 1,
        };
        assert_eq!(
            render_check(&response),
            "status: ok\n\
             excuse_file: ../my excuses.txt\n\
             report: ../build été/lcov.info\n\
             lines:\n\
             \x20 covered: 0\n\
             \x20 excused: 5000000000\n\
             \x20 unexcused: 1\n\
             entry_problems: 0\n\
             coverage_problems: 0\n"
        );
    }

    #[test]
    fn text_ends_with_a_single_newline() {
        for response in [
            response(vec![], vec![]),
            response(vec![stale(12, "lib/a.ex:1")], vec![uncovered("lib/a.ex:2")]),
        ] {
            let text = render_check(&response);
            assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
        }
    }
}

mod entry_problems {
    use super::*;

    #[test]
    fn problems_with_only_an_entry() {
        let cases = [
            (
                EntryProblemReport::OutsideRoot {
                    entry: entry(6, "../other/a.ex:1", "a reason"),
                },
                "outside_root",
                "../other/a.ex:1",
            ),
            (
                EntryProblemReport::MissingFile {
                    entry: entry(6, "lib/gone.ex:3-4", "a reason"),
                },
                "missing_file",
                "lib/gone.ex:3-4",
            ),
            (
                EntryProblemReport::NotAFile {
                    entry: entry(6, "lib:1", "a reason"),
                },
                "not_a_file",
                "lib:1",
            ),
            (stale(6, "lib/a.ex:10-14"), "stale", "lib/a.ex:10-14"),
        ];
        for (problem, kind, range) in cases {
            assert_eq!(
                lists(&response(vec![problem], vec![])),
                format!(
                    "entry_problems: 1\n\
                     \x20 - kind: {kind}\n\
                     \x20   entry: {range}\n\
                     \x20   line: 6\n\
                     \x20   reason: a reason\n\
                     coverage_problems: 0\n"
                )
            );
        }
    }

    #[test]
    fn past_end_of_file_shows_the_lines_of_the_file() {
        let problem = EntryProblemReport::PastEndOfFile {
            entry: entry(13, "lib/a.ex:30-50", "a reason"),
            file_lines: 40,
        };
        assert_eq!(
            lists(&response(vec![problem], vec![])),
            "entry_problems: 1\n\
             \x20 - kind: past_end_of_file\n\
             \x20   entry: lib/a.ex:30-50\n\
             \x20   line: 13\n\
             \x20   reason: a reason\n\
             \x20   file_lines: 40\n\
             coverage_problems: 0\n"
        );
    }

    #[test]
    fn overlap_shows_the_other_entry() {
        let problem = EntryProblemReport::Overlap {
            entry: entry(12, "lib/a.ex:10-14", "a reason"),
            other: OtherEntry {
                line: 15,
                range: "lib/a.ex:12".to_string(),
            },
        };
        assert_eq!(
            lists(&response(vec![problem], vec![])),
            "entry_problems: 1\n\
             \x20 - kind: overlap\n\
             \x20   entry: lib/a.ex:10-14\n\
             \x20   line: 12\n\
             \x20   reason: a reason\n\
             \x20   other: lib/a.ex:12\n\
             \x20   other_line: 15\n\
             coverage_problems: 0\n"
        );
    }

    #[test]
    fn hash_and_separate_path_fields_are_not_printed() {
        let text = render_check(&response(vec![stale(12, "lib/a.ex:10-14")], vec![]));
        assert!(!text.contains("a1b2c3d4e5f6"), "{text}");
        assert!(!text.contains("unused/in/text.ex"), "{text}");
    }

    #[test]
    fn reason_and_quoted_range_are_printed_as_they_are() {
        let problem = EntryProblemReport::Stale {
            entry: entry(
                7,
                "\"docs/my \\\"file\\\" #1.ex\":3",
                "Defensive: never reached, see #12 - \"quoted\" \ttab",
            ),
        };
        assert_eq!(
            lists(&response(vec![problem], vec![])),
            "entry_problems: 1\n\
             \x20 - kind: stale\n\
             \x20   entry: \"docs/my \\\"file\\\" #1.ex\":3\n\
             \x20   line: 7\n\
             \x20   reason: Defensive: never reached, see #12 - \"quoted\" \ttab\n\
             coverage_problems: 0\n"
        );
    }

    #[test]
    fn problems_keep_their_order() {
        assert_eq!(
            lists(&response(
                vec![
                    stale(9, "lib/z.ex:1"),
                    stale(6, "lib/a.ex:1"),
                    stale(7, "lib/m.ex:1"),
                ],
                vec![]
            )),
            "entry_problems: 3\n\
             \x20 - kind: stale\n\
             \x20   entry: lib/z.ex:1\n\
             \x20   line: 9\n\
             \x20   reason: a reason\n\
             \x20 - kind: stale\n\
             \x20   entry: lib/a.ex:1\n\
             \x20   line: 6\n\
             \x20   reason: a reason\n\
             \x20 - kind: stale\n\
             \x20   entry: lib/m.ex:1\n\
             \x20   line: 7\n\
             \x20   reason: a reason\n\
             coverage_problems: 0\n"
        );
    }
}

mod coverage_problems {
    use super::*;

    #[test]
    fn uncovered_block() {
        assert_eq!(
            lists(&response(
                vec![],
                vec![uncovered("lib/a.ex:20-22"), uncovered("lib/a.ex:30")]
            )),
            "entry_problems: 0\n\
             coverage_problems: 2\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:20-22\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:30\n"
        );
    }

    #[test]
    fn entry_holding_covered_lines() {
        let problem = ExcusedCovered {
            entry: entry(12, "lib/a.ex:10-14", "a reason"),
            covered: vec![12],
        };
        assert_eq!(
            lists(&response(vec![], vec![problem])),
            "entry_problems: 0\n\
             coverage_problems: 1\n\
             \x20 - kind: excused_covered\n\
             \x20   entry: lib/a.ex:10-14\n\
             \x20   line: 12\n\
             \x20   reason: a reason\n\
             \x20   covered: 12\n"
        );
    }

    fn covered_text(covered: Vec<u32>) -> String {
        let problem = ExcusedCovered {
            entry: entry(12, "lib/a.ex:1-99", "a reason"),
            covered,
        };
        let text = lists(&response(vec![], vec![problem]));
        let line = text
            .lines()
            .find(|line| line.starts_with("    covered: "))
            .unwrap_or_else(|| panic!("no covered line in:\n{text}"));
        line["    covered: ".len()..].to_string()
    }

    #[test]
    fn covered_lines_are_separated_by_commas() {
        assert_eq!(covered_text(vec![3, 7, 20]), "3, 7, 20");
    }

    #[test]
    fn consecutive_covered_lines_are_written_as_a_range() {
        assert_eq!(covered_text(vec![10, 11, 12]), "10-12");
        assert_eq!(covered_text(vec![10, 11]), "10-11");
        assert_eq!(
            covered_text(vec![3, 10, 11, 12, 20, 30, 31]),
            "3, 10-12, 20, 30-31"
        );
        assert_eq!(covered_text(vec![1, 3, 5]), "1, 3, 5");
    }

    #[test]
    fn largest_covered_lines() {
        assert_eq!(
            covered_text(vec![u32::MAX - 2, u32::MAX - 1, u32::MAX]),
            "4294967293-4294967295"
        );
        assert_eq!(covered_text(vec![1, u32::MAX]), "1, 4294967295");
    }

    #[test]
    fn many_covered_lines() {
        assert_eq!(covered_text((1..=50_000).collect()), "1-50000");
    }

    #[test]
    fn entry_with_nothing_to_excuse() {
        let problem = NothingToExcuse {
            entry: entry(14, "lib/b.ex:1", "a reason"),
        };
        assert_eq!(
            lists(&response(vec![], vec![problem])),
            "entry_problems: 0\n\
             coverage_problems: 1\n\
             \x20 - kind: nothing_to_excuse\n\
             \x20   entry: lib/b.ex:1\n\
             \x20   line: 14\n\
             \x20   reason: a reason\n"
        );
    }

    #[test]
    fn both_lists() {
        assert_eq!(
            lists(&response(
                vec![stale(12, "lib/a.ex:10-14")],
                vec![uncovered("lib/a.ex:10-14")]
            )),
            "entry_problems: 1\n\
             \x20 - kind: stale\n\
             \x20   entry: lib/a.ex:10-14\n\
             \x20   line: 12\n\
             \x20   reason: a reason\n\
             coverage_problems: 1\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:10-14\n"
        );
    }
}

mod limits {
    use super::*;

    fn many_uncovered(count: u32) -> Vec<CoverageProblemReport> {
        (1..=count)
            .map(|n| uncovered(&format!("lib/a.ex:{n}")))
            .collect()
    }

    fn many_stale(count: u32) -> Vec<EntryProblemReport> {
        (1..=count)
            .map(|n| stale(n + 5, &format!("lib/a.ex:{n}")))
            .collect()
    }

    fn limited(entry_limit: u32, coverage_limit: u32, stale: u32, uncovered: u32) -> String {
        let mut response = response(many_stale(stale), many_uncovered(uncovered));
        response.max_entry_problems_shown = entry_limit;
        response.max_coverage_problems_shown = coverage_limit;
        lists(&response)
    }

    #[test]
    fn list_shorter_than_its_limit_is_printed_whole() {
        assert_eq!(
            limited(5, 5, 0, 2),
            "entry_problems: 0\n\
             coverage_problems: 2\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:1\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:2\n"
        );
    }

    #[test]
    fn list_as_long_as_its_limit_is_printed_whole() {
        assert_eq!(
            limited(5, 2, 0, 2),
            "entry_problems: 0\n\
             coverage_problems: 2\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:1\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:2\n"
        );
    }

    #[test]
    fn longer_list_is_cut_and_counts_the_rest() {
        assert_eq!(
            limited(5, 2, 0, 5),
            "entry_problems: 0\n\
             coverage_problems: 5\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:1\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:2\n\
             \x20 and 3 other problems\n"
        );
    }

    #[test]
    fn one_problem_left_is_written_in_the_singular() {
        assert_eq!(
            limited(5, 1, 0, 2),
            "entry_problems: 0\n\
             coverage_problems: 2\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:1\n\
             \x20 and 1 other problem\n"
        );
    }

    #[test]
    fn limit_of_zero_prints_only_the_count() {
        assert_eq!(
            limited(0, 0, 2, 3),
            "entry_problems: 2\ncoverage_problems: 3\n"
        );
    }

    #[test]
    fn each_list_has_its_own_limit() {
        assert_eq!(
            limited(1, 2, 3, 3),
            "entry_problems: 3\n\
             \x20 - kind: stale\n\
             \x20   entry: lib/a.ex:1\n\
             \x20   line: 6\n\
             \x20   reason: a reason\n\
             \x20 and 2 other problems\n\
             coverage_problems: 3\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:1\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:2\n\
             \x20 and 1 other problem\n"
        );
    }

    #[test]
    fn default_limits_of_the_frontmatter() {
        let text = lists(&response(many_stale(6), many_uncovered(101)));
        assert_eq!(text.matches("- kind: stale").count(), 5);
        assert_eq!(text.matches("- kind: uncovered").count(), 100);
        assert!(text.contains("entry_problems: 6\n"), "{text}");
        assert!(text.contains("coverage_problems: 101\n"), "{text}");
        assert_eq!(text.matches("  and 1 other problem\n").count(), 2);
    }

    #[test]
    fn largest_limit() {
        let text = limited(u32::MAX, u32::MAX, 3, 3);
        assert_eq!(text.matches("- kind:").count(), 6);
        assert!(!text.contains("other problem"), "{text}");
    }

    #[test]
    fn very_long_list_under_a_small_limit() {
        let text = limited(5, 3, 0, 200_000);
        assert_eq!(text.matches("- kind: uncovered").count(), 3);
        assert!(text.ends_with("  and 199997 other problems\n"), "{text}");
    }
}

mod pointers {
    use super::*;

    fn overlap(line: u32) -> EntryProblemReport {
        EntryProblemReport::Overlap {
            entry: entry(line, "lib/a.ex:1-3", "a reason"),
            other: OtherEntry {
                line: line + 1,
                range: "lib/a.ex:3".to_string(),
            },
        }
    }

    fn nothing_to_excuse(line: u32) -> CoverageProblemReport {
        NothingToExcuse {
            entry: entry(line, "lib/b.ex:1", "a reason"),
        }
    }

    #[test]
    fn no_pointer_without_problems() {
        let text = render_check(&response(vec![], vec![]));
        assert!(!text.contains("how to fix"), "{text}");
        assert!(!text.contains("excuse explain"), "{text}");
    }

    #[test]
    fn a_single_kind() {
        assert_eq!(
            render_check(&response(vec![], vec![uncovered("lib/a.ex:2-3")])),
            format!(
                "status: problems_found\n\
                 {HEADER}\
                 entry_problems: 0\n\
                 coverage_problems: 1\n\
                 \x20 - kind: uncovered\n\
                 \x20   range: lib/a.ex:2-3\n\
                 \n\
                 how to fix it:\n\
                 \x20 excuse explain check uncovered\n"
            )
        );
    }

    #[test]
    fn each_kind_once_entry_problems_first_in_the_order_of_their_first_problem() {
        let text = render_check(&response(
            vec![
                overlap(7),
                stale(9, "lib/a.ex:10"),
                overlap(11),
                EntryProblemReport::MissingFile {
                    entry: entry(13, "lib/gone.ex:1", "a reason"),
                },
            ],
            vec![
                nothing_to_excuse(3),
                uncovered("lib/c.ex:1"),
                nothing_to_excuse(4),
                ExcusedCovered {
                    entry: entry(5, "lib/d.ex:1-2", "a reason"),
                    covered: vec![1],
                },
            ],
        ));
        assert!(
            text.ends_with(
                "\n\
                 how to fix them:\n\
                 \x20 excuse explain check overlap\n\
                 \x20 excuse explain check stale\n\
                 \x20 excuse explain check missing_file\n\
                 \x20 excuse explain check nothing_to_excuse\n\
                 \x20 excuse explain check uncovered\n\
                 \x20 excuse explain check excused_covered\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn kinds_cut_by_the_limits_are_pointed_to() {
        let mut response = response(
            vec![stale(6, "lib/a.ex:1"), overlap(7)],
            vec![uncovered("lib/a.ex:9"), nothing_to_excuse(8)],
        );
        response.max_entry_problems_shown = 1;
        response.max_coverage_problems_shown = 1;
        let text = render_check(&response);
        assert!(text.contains("  and 1 other problem\n"), "{text}");
        assert!(
            text.ends_with(
                "\n\
                 how to fix them:\n\
                 \x20 excuse explain check stale\n\
                 \x20 excuse explain check overlap\n\
                 \x20 excuse explain check uncovered\n\
                 \x20 excuse explain check nothing_to_excuse\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn limits_of_zero() {
        let mut response = response(vec![overlap(7)], vec![uncovered("lib/a.ex:9")]);
        response.max_entry_problems_shown = 0;
        response.max_coverage_problems_shown = 0;
        assert_eq!(
            render_check(&response),
            format!(
                "status: problems_found\n\
                 {HEADER}\
                 entry_problems: 1\n\
                 coverage_problems: 1\n\
                 \n\
                 how to fix them:\n\
                 \x20 excuse explain check overlap\n\
                 \x20 excuse explain check uncovered\n"
            )
        );
    }

    #[test]
    fn every_kind_of_entry_problem() {
        let text = render_check(&response(
            vec![
                EntryProblemReport::OutsideRoot {
                    entry: entry(6, "../other/a.ex:1", "a reason"),
                },
                EntryProblemReport::NotAFile {
                    entry: entry(7, "lib:1", "a reason"),
                },
                EntryProblemReport::PastEndOfFile {
                    entry: entry(8, "lib/a.ex:30-50", "a reason"),
                    file_lines: 40,
                },
            ],
            vec![],
        ));
        assert!(
            text.ends_with(
                "\n\
                 how to fix them:\n\
                 \x20 excuse explain check outside_root\n\
                 \x20 excuse explain check not_a_file\n\
                 \x20 excuse explain check past_end_of_file\n"
            ),
            "{text}"
        );
    }
}
