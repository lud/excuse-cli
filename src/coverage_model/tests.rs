use super::LineState::{Covered, NotInstrumented, Uncovered};
use super::*;

const HIT: bool = true;
const NOT_HIT: bool = false;

fn coverage(records: &[(&str, u32, bool)]) -> Coverage {
    let mut coverage = Coverage::new();
    for &(path, line, hit) in records {
        if let Err(err) = coverage.record(path, line, hit) {
            panic!("recording {path}:{line} (hit: {hit}) failed: {err:?}");
        }
    }
    coverage
}

mod line_state {
    use super::*;

    #[test]
    fn line_with_hits_is_covered() {
        let coverage = coverage(&[("lib/a.ex", 3, HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 3), Covered);
    }

    #[test]
    fn line_without_hits_is_uncovered() {
        let coverage = coverage(&[("lib/a.ex", 3, NOT_HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 3), Uncovered);
    }

    #[test]
    fn line_never_recorded_is_not_instrumented() {
        let coverage = coverage(&[("lib/a.ex", 3, HIT), ("lib/a.ex", 5, NOT_HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 1), NotInstrumented);
        assert_eq!(coverage.line_state("lib/a.ex", 2), NotInstrumented);
        assert_eq!(coverage.line_state("lib/a.ex", 4), NotInstrumented);
        assert_eq!(coverage.line_state("lib/a.ex", 6), NotInstrumented);
    }

    #[test]
    fn line_of_an_unknown_file_is_not_instrumented() {
        let coverage = coverage(&[("lib/a.ex", 3, HIT)]);
        assert_eq!(coverage.line_state("lib/b.ex", 3), NotInstrumented);
    }

    #[test]
    fn every_line_of_a_new_coverage_is_not_instrumented() {
        let coverage = Coverage::new();
        assert_eq!(coverage.line_state("lib/a.ex", 1), NotInstrumented);
    }

    #[test]
    fn line_zero_is_not_instrumented() {
        let coverage = coverage(&[("lib/a.ex", 1, HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 0), NotInstrumented);
    }

    #[test]
    fn first_line() {
        let coverage = coverage(&[("lib/a.ex", 1, NOT_HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 1), Uncovered);
        assert_eq!(coverage.line_state("lib/a.ex", 2), NotInstrumented);
    }

    #[test]
    fn largest_line_number() {
        let coverage = coverage(&[("lib/a.ex", u32::MAX, NOT_HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", u32::MAX), Uncovered);
        assert_eq!(
            coverage.line_state("lib/a.ex", u32::MAX - 1),
            NotInstrumented
        );
    }

    #[test]
    fn same_line_number_in_two_files() {
        let coverage = coverage(&[("lib/a.ex", 3, HIT), ("lib/b.ex", 3, NOT_HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 3), Covered);
        assert_eq!(coverage.line_state("lib/b.ex", 3), Uncovered);
    }
}

mod union {
    use super::*;

    #[test]
    fn uncovered_then_covered_is_covered() {
        let coverage = coverage(&[("lib/a.ex", 3, NOT_HIT), ("lib/a.ex", 3, HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 3), Covered);
    }

    #[test]
    fn covered_then_uncovered_is_covered() {
        let coverage = coverage(&[("lib/a.ex", 3, HIT), ("lib/a.ex", 3, NOT_HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 3), Covered);
    }

    #[test]
    fn uncovered_twice_is_uncovered() {
        let coverage = coverage(&[("lib/a.ex", 3, NOT_HIT), ("lib/a.ex", 3, NOT_HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 3), Uncovered);
    }

    #[test]
    fn covered_twice_is_covered() {
        let coverage = coverage(&[("lib/a.ex", 3, HIT), ("lib/a.ex", 3, HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 3), Covered);
    }

    #[test]
    fn one_hit_among_many_records_is_enough() {
        let coverage = coverage(&[
            ("lib/a.ex", 3, NOT_HIT),
            ("lib/a.ex", 3, NOT_HIT),
            ("lib/a.ex", 3, HIT),
            ("lib/a.ex", 3, NOT_HIT),
            ("lib/a.ex", 3, NOT_HIT),
        ]);
        assert_eq!(coverage.line_state("lib/a.ex", 3), Covered);
    }

    #[test]
    fn file_listed_twice_keeps_the_lines_of_both_listings() {
        let coverage = coverage(&[
            ("lib/a.ex", 1, HIT),
            ("lib/a.ex", 2, NOT_HIT),
            ("lib/b.ex", 1, HIT),
            ("lib/a.ex", 2, HIT),
            ("lib/a.ex", 4, NOT_HIT),
        ]);
        assert_eq!(
            coverage.instrumented_lines("lib/a.ex"),
            vec![(1, Covered), (2, Covered), (4, Uncovered)]
        );
        assert_eq!(coverage.instrumented_lines("lib/b.ex"), vec![(1, Covered)]);
        assert_eq!(coverage.files(), vec!["lib/a.ex", "lib/b.ex"]);
    }

    #[test]
    fn hit_in_one_file_does_not_cover_the_other() {
        let coverage = coverage(&[
            ("lib/a.ex", 3, NOT_HIT),
            ("lib/b.ex", 3, HIT),
            ("lib/a.ex", 3, NOT_HIT),
        ]);
        assert_eq!(coverage.line_state("lib/a.ex", 3), Uncovered);
    }
}

mod paths {
    use super::*;

    #[test]
    fn paths_are_compared_as_given() {
        let coverage = coverage(&[
            ("lib/a.ex", 1, HIT),
            ("./lib/a.ex", 2, HIT),
            ("lib/../lib/a.ex", 3, HIT),
            ("/project/lib/a.ex", 4, HIT),
            ("lib//a.ex", 5, HIT),
            ("lib\\a.ex", 6, HIT),
        ]);
        assert_eq!(coverage.instrumented_lines("lib/a.ex"), vec![(1, Covered)]);
        assert_eq!(
            coverage.instrumented_lines("./lib/a.ex"),
            vec![(2, Covered)]
        );
        assert_eq!(
            coverage.instrumented_lines("lib/../lib/a.ex"),
            vec![(3, Covered)]
        );
        assert_eq!(
            coverage.instrumented_lines("/project/lib/a.ex"),
            vec![(4, Covered)]
        );
        assert_eq!(coverage.instrumented_lines("lib//a.ex"), vec![(5, Covered)]);
        assert_eq!(coverage.instrumented_lines("lib\\a.ex"), vec![(6, Covered)]);
        assert_eq!(coverage.files().len(), 6);
    }

    #[test]
    fn paths_are_case_sensitive() {
        let coverage = coverage(&[("lib/a.ex", 1, HIT), ("lib/A.ex", 1, NOT_HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 1), Covered);
        assert_eq!(coverage.line_state("lib/A.ex", 1), Uncovered);
    }

    #[test]
    fn path_with_spaces_quotes_colon_and_hash() {
        let path = "docs/my \"file\" #1:2.ex";
        let coverage = coverage(&[(path, 7, NOT_HIT)]);
        assert_eq!(coverage.line_state(path, 7), Uncovered);
        assert_eq!(coverage.files(), vec![path]);
    }

    #[test]
    fn unicode_path() {
        let coverage = coverage(&[("lib/été/日本.ex", 2, HIT)]);
        assert_eq!(coverage.line_state("lib/été/日本.ex", 2), Covered);
    }

    #[test]
    fn composed_and_decomposed_unicode_are_different_paths() {
        let composed = "lib/\u{e9}.ex";
        let decomposed = "lib/e\u{301}.ex";
        let coverage = coverage(&[(composed, 1, HIT)]);
        assert_eq!(coverage.line_state(composed, 1), Covered);
        assert_eq!(coverage.line_state(decomposed, 1), NotInstrumented);
    }

    #[test]
    fn path_that_is_a_prefix_of_another() {
        let coverage = coverage(&[("lib/a.ex", 1, HIT), ("lib/a.exs", 1, NOT_HIT)]);
        assert_eq!(coverage.line_state("lib/a.ex", 1), Covered);
        assert_eq!(coverage.line_state("lib/a.exs", 1), Uncovered);
        assert_eq!(coverage.line_state("lib/a", 1), NotInstrumented);
    }
}

mod files {
    use super::*;

    #[test]
    fn new_coverage_has_no_files() {
        assert_eq!(Coverage::new().files(), Vec::<&str>::new());
    }

    #[test]
    fn file_with_a_recorded_line_is_listed() {
        assert_eq!(coverage(&[("lib/a.ex", 1, HIT)]).files(), vec!["lib/a.ex"]);
        assert_eq!(
            coverage(&[("lib/a.ex", 1, NOT_HIT)]).files(),
            vec!["lib/a.ex"]
        );
    }

    #[test]
    fn file_is_listed_once() {
        let coverage = coverage(&[
            ("lib/a.ex", 1, HIT),
            ("lib/a.ex", 2, HIT),
            ("lib/a.ex", 1, NOT_HIT),
        ]);
        assert_eq!(coverage.files(), vec!["lib/a.ex"]);
    }

    #[test]
    fn files_are_sorted_whatever_the_recording_order() {
        let coverage = coverage(&[
            ("lib/c.ex", 1, HIT),
            ("lib/a.ex", 1, HIT),
            ("test/a.exs", 1, HIT),
            ("lib/b.ex", 1, HIT),
            ("lib/a.ex", 2, HIT),
        ]);
        assert_eq!(
            coverage.files(),
            vec!["lib/a.ex", "lib/b.ex", "lib/c.ex", "test/a.exs"]
        );
    }

    #[test]
    fn files_are_sorted_character_by_character() {
        let coverage = coverage(&[
            ("lib/é.ex", 1, HIT),
            ("lib/a.ex", 1, HIT),
            ("lib/a/b.ex", 1, HIT),
            ("lib/B.ex", 1, HIT),
            ("lib/a-b.ex", 1, HIT),
            ("lib/10.ex", 1, HIT),
            ("lib/9.ex", 1, HIT),
            ("./lib/a.ex", 1, HIT),
        ]);
        assert_eq!(
            coverage.files(),
            vec![
                "./lib/a.ex",
                "lib/10.ex",
                "lib/9.ex",
                "lib/B.ex",
                "lib/a-b.ex",
                "lib/a.ex",
                "lib/a/b.ex",
                "lib/é.ex",
            ]
        );
    }
}

mod instrumented_lines {
    use super::*;

    #[test]
    fn unknown_file_has_no_instrumented_lines() {
        let coverage = coverage(&[("lib/a.ex", 1, HIT)]);
        assert_eq!(coverage.instrumented_lines("lib/b.ex"), vec![]);
        assert_eq!(Coverage::new().instrumented_lines("lib/a.ex"), vec![]);
    }

    #[test]
    fn lines_carry_their_state() {
        let coverage = coverage(&[
            ("lib/a.ex", 1, HIT),
            ("lib/a.ex", 2, NOT_HIT),
            ("lib/a.ex", 3, HIT),
        ]);
        assert_eq!(
            coverage.instrumented_lines("lib/a.ex"),
            vec![(1, Covered), (2, Uncovered), (3, Covered)]
        );
    }

    #[test]
    fn lines_are_sorted_whatever_the_recording_order() {
        let coverage = coverage(&[
            ("lib/a.ex", 30, NOT_HIT),
            ("lib/a.ex", 4, HIT),
            ("lib/a.ex", 100, HIT),
            ("lib/a.ex", 9, NOT_HIT),
            ("lib/a.ex", 10, HIT),
        ]);
        assert_eq!(
            coverage.instrumented_lines("lib/a.ex"),
            vec![
                (4, Covered),
                (9, Uncovered),
                (10, Covered),
                (30, Uncovered),
                (100, Covered),
            ]
        );
    }

    #[test]
    fn line_recorded_several_times_is_listed_once() {
        let coverage = coverage(&[
            ("lib/a.ex", 2, NOT_HIT),
            ("lib/a.ex", 1, NOT_HIT),
            ("lib/a.ex", 2, HIT),
            ("lib/a.ex", 1, NOT_HIT),
        ]);
        assert_eq!(
            coverage.instrumented_lines("lib/a.ex"),
            vec![(1, Uncovered), (2, Covered)]
        );
    }

    #[test]
    fn lines_not_instrumented_are_left_out() {
        let coverage = coverage(&[("lib/a.ex", 2, HIT), ("lib/a.ex", 50, NOT_HIT)]);
        assert_eq!(
            coverage.instrumented_lines("lib/a.ex"),
            vec![(2, Covered), (50, Uncovered)]
        );
    }

    #[test]
    fn lines_of_other_files_are_left_out() {
        let coverage = coverage(&[
            ("lib/a.ex", 1, HIT),
            ("lib/b.ex", 2, NOT_HIT),
            ("lib/a.ex", 3, NOT_HIT),
        ]);
        assert_eq!(
            coverage.instrumented_lines("lib/a.ex"),
            vec![(1, Covered), (3, Uncovered)]
        );
        assert_eq!(
            coverage.instrumented_lines("lib/b.ex"),
            vec![(2, Uncovered)]
        );
    }

    #[test]
    fn first_and_largest_line_numbers() {
        let coverage = coverage(&[("lib/a.ex", u32::MAX, HIT), ("lib/a.ex", 1, NOT_HIT)]);
        assert_eq!(
            coverage.instrumented_lines("lib/a.ex"),
            vec![(1, Uncovered), (u32::MAX, Covered)]
        );
    }

    #[test]
    fn very_long_file() {
        let mut coverage = Coverage::new();
        for line in (1..=200_000u32).rev() {
            coverage
                .record("lib/long.ex", line, line % 3 == 0)
                .expect("recording a valid line");
        }

        let lines = coverage.instrumented_lines("lib/long.ex");
        assert_eq!(lines.len(), 200_000);
        assert_eq!(lines[0], (1, Uncovered));
        assert_eq!(lines[2], (3, Covered));
        assert_eq!(lines[199_999], (200_000, Uncovered));
        assert!(lines.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(coverage.line_state("lib/long.ex", 99_999), Covered);
        assert_eq!(coverage.line_state("lib/long.ex", 100_000), Uncovered);
        assert_eq!(coverage.line_state("lib/long.ex", 200_001), NotInstrumented);
    }
}

mod is_empty {
    use super::*;

    #[test]
    fn new_coverage_is_empty() {
        assert!(Coverage::new().is_empty());
    }

    #[test]
    fn coverage_with_a_covered_line_is_not_empty() {
        assert!(!coverage(&[("lib/a.ex", 1, HIT)]).is_empty());
    }

    #[test]
    fn coverage_with_an_uncovered_line_is_not_empty() {
        assert!(!coverage(&[("lib/a.ex", 1, NOT_HIT)]).is_empty());
    }
}

mod line_zero {
    use super::*;

    fn assert_line_zero(result: Result<(), CoverageError>, expected_path: &str) {
        assert_eq!(
            result,
            Err(CoverageError::LineZero {
                path: expected_path.to_string()
            })
        );
    }

    #[test]
    fn line_zero_is_refused_with_its_path() {
        let mut coverage = Coverage::new();
        assert_line_zero(coverage.record("lib/a.ex", 0, HIT), "lib/a.ex");
        assert_line_zero(coverage.record("lib/b.ex", 0, NOT_HIT), "lib/b.ex");
    }

    #[test]
    fn refused_record_leaves_a_new_coverage_empty() {
        let mut coverage = Coverage::new();
        let _ = coverage.record("lib/a.ex", 0, HIT);
        assert!(coverage.is_empty());
        assert_eq!(coverage.files(), Vec::<&str>::new());
        assert_eq!(coverage.instrumented_lines("lib/a.ex"), vec![]);
        assert_eq!(coverage.line_state("lib/a.ex", 0), NotInstrumented);
    }

    #[test]
    fn refused_record_leaves_the_other_records_untouched() {
        let mut coverage = coverage(&[("lib/a.ex", 1, NOT_HIT), ("lib/b.ex", 2, HIT)]);
        assert_line_zero(coverage.record("lib/a.ex", 0, HIT), "lib/a.ex");
        assert_line_zero(coverage.record("lib/c.ex", 0, HIT), "lib/c.ex");
        assert_eq!(coverage.files(), vec!["lib/a.ex", "lib/b.ex"]);
        assert_eq!(
            coverage.instrumented_lines("lib/a.ex"),
            vec![(1, Uncovered)]
        );
        assert_eq!(coverage.instrumented_lines("lib/b.ex"), vec![(2, Covered)]);
    }

    #[test]
    fn recording_goes_on_after_a_refused_record() {
        let mut coverage = Coverage::new();
        let _ = coverage.record("lib/a.ex", 0, HIT);
        coverage
            .record("lib/a.ex", 1, HIT)
            .expect("recording a valid line");
        assert_eq!(coverage.instrumented_lines("lib/a.ex"), vec![(1, Covered)]);
    }
}
