use super::CoverageProblemReport::{ExcusedCovered, NothingToExcuse, Uncovered};
use super::*;
use crate::coverage_report::ReportError;
use crate::entry_checks::EntryCheckError;
use crate::excuse_document::DocumentError;
use crate::excuse_hasher;
use crate::paths::DiscoveryError;
use crate::test_support::{Locked, TestDir};

// Hashes of known blocks, established in the hasher tests.
const A: &str = "e6c632b61e96"; // the line `a`
const A_B: &str = "c60f8ba575c1"; // the lines `a` and `b`
const OTHER: &str = "0123456789ab"; // matches none of the blocks used here

// The frontmatter of the test projects takes the first five lines of the excuse
// file, so its first body line is line 6.
const FRONTMATTER: &str =
    "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

// `lib/a.ex`: line 1 covered, lines 2 and 3 (`a`, `b`) uncovered, line 4 covered.
const SOURCE: &str = "x\na\nb\ny\n";
const REPORT: &str = "SF:lib/a.ex\nDA:1,1\nDA:2,0\nDA:3,0\nDA:4,1\nend_of_record\n";

fn project(excuses: &str) -> TestDir {
    let tmp = TestDir::new();
    tmp.file("proj/lib/a.ex", SOURCE);
    tmp.file("proj/cover/lcov.info", REPORT);
    tmp.file("proj/test-excuses.txt", format!("{FRONTMATTER}{excuses}"));
    tmp
}

fn options(cwd: &str) -> CheckOptions {
    CheckOptions {
        cwd: cwd.to_string(),
        exfile: None,
        run_coverage: false,
    }
}

fn run_with(options: &CheckOptions) -> (Result<CheckResponse, Error>, Vec<Warning>) {
    let mut warnings = Vec::new();
    let result = check(options, &mut |notice| match notice {
        Notice::Warning(warning) => warnings.push(warning),
        other => panic!("unexpected notice {other:?}"),
    });
    (result, warnings)
}

fn run(cwd: &str) -> CheckResponse {
    match run_with(&options(cwd)).0 {
        Ok(response) => response,
        Err(err) => panic!("check failed: {err:?}"),
    }
}

fn error(options: &CheckOptions) -> Error {
    match run_with(options).0 {
        Err(err) => err,
        Ok(response) => panic!("expected an error, got {response:?}"),
    }
}

fn entry_ref(line: u32, range: &str, path: &str, lines: (u32, u32), hash: &str) -> EntryRef {
    EntryRef {
        line,
        range: range.to_string(),
        path: path.to_string(),
        start: lines.0,
        end: lines.1,
        hash: hash.to_string(),
        reason: "a reason".to_string(),
    }
}

fn uncovered(range: &str, path: &str, lines: (u32, u32)) -> CoverageProblemReport {
    Uncovered {
        range: range.to_string(),
        path: path.to_string(),
        start: lines.0,
        end: lines.1,
    }
}

fn hash_of(content: &str, range: (u32, u32)) -> String {
    excuse_hasher::from_bytes(content.as_bytes())
        .hash_range(range)
        .expect("hashing a range of the test content")
}

mod without_problems {
    use super::*;

    #[test]
    fn every_uncovered_line_is_excused() {
        let tmp = project(&format!("lib/a.ex:2-3 {A_B} a reason\n"));
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response,
            CheckResponse {
                status: Status::Ok,
                excuse_file: "test-excuses.txt".to_string(),
                report: "cover/lcov.info".to_string(),
                lines: LineCounts {
                    covered: 2,
                    excused: 2,
                    unexcused: 0,
                },
                entry_problems: vec![],
                coverage_problems: vec![],
                max_entry_problems_shown: 5,
                max_coverage_problems_shown: 100,
            }
        );
    }

    #[test]
    fn fully_covered_project_without_entries() {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "x\ny\n");
        tmp.file(
            "proj/cover/lcov.info",
            "SF:lib/a.ex\nDA:1,1\nDA:2,5\nend_of_record\n",
        );
        tmp.file("proj/test-excuses.txt", FRONTMATTER);
        let response = run(&tmp.path("proj"));
        assert_eq!(response.status, Status::Ok);
        assert_eq!(
            response.lines,
            LineCounts {
                covered: 2,
                excused: 0,
                unexcused: 0
            }
        );
        assert_eq!(response.entry_problems, vec![]);
        assert_eq!(response.coverage_problems, vec![]);
    }

    #[test]
    fn single_line_entries() {
        let tmp = project(&format!(
            "lib/a.ex:2 {A} a reason\nlib/a.ex:3 {} a reason\n",
            hash_of(SOURCE, (3, 3))
        ));
        let response = run(&tmp.path("proj"));
        assert_eq!(response.status, Status::Ok);
        assert_eq!(response.lines.excused, 2);
    }

    #[test]
    fn limits_come_from_the_frontmatter() {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "x\n");
        tmp.file("proj/lcov.info", "SF:lib/a.ex\nDA:1,1\nend_of_record\n");
        tmp.file(
            "proj/test-excuses.txt",
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"lcov.info\"\nmax_entry_problems_shown = 2\nmax_coverage_problems_shown = 0\n+++\n",
        );
        let response = run(&tmp.path("proj"));
        assert_eq!(response.max_entry_problems_shown, 2);
        assert_eq!(response.max_coverage_problems_shown, 0);
        assert_eq!(response.report, "lcov.info");
    }

    #[test]
    fn check_does_not_write_the_excuse_file() {
        let excuses =
            format!("\n\n# unsorted, with   spacing\nlib/a.ex:2-3   {A_B}   a reason  \n");
        let tmp = project(&excuses);
        let file = tmp.path("proj/test-excuses.txt");
        let before = std::fs::read(&file).expect("reading the excuse file");
        run(&tmp.path("proj"));
        let after = std::fs::read(&file).expect("reading the excuse file");
        assert_eq!(before, after);
    }
}

mod grouped_entries {
    use super::*;

    #[test]
    fn every_uncovered_line_is_excused() {
        let a = hash_of(SOURCE, (2, 2));
        let b = hash_of(SOURCE, (3, 3));
        let tmp = project(&format!(
            "\nlib/a.ex\n# why\n:2         {a} a reason\n:3         {b} another\n"
        ));
        assert_eq!(run(&tmp.path("proj")).status, Status::Ok);
    }

    #[test]
    fn version_1_file_is_checked_and_left_untouched() {
        let a_b = hash_of(SOURCE, (2, 3));
        let tmp = project("");
        let version_1 = FRONTMATTER.replace("version = 2", "version = 1");
        let text = format!("{version_1}lib/a.ex:2-3 {a_b} a reason\n");
        let path = tmp.file("proj/test-excuses.txt", &text);
        assert_eq!(run(&tmp.path("proj")).status, Status::Ok);
        assert_eq!(std::fs::read_to_string(path).expect("reading"), text);
    }

    #[test]
    fn word_of_a_wrapped_reason_read_as_a_path_is_a_missing_file() {
        let a = hash_of(SOURCE, (2, 2));
        let b = hash_of(SOURCE, (3, 3));
        let tmp = project(&format!(
            "\nlib/a.ex\n:2         {a} Only fails without\nroot\n:3         {b} another\n"
        ));
        let response = run(&tmp.path("proj"));
        assert_eq!(response.status, Status::ProblemsFound);
        let json = serde_json::to_value(&response).expect("encoding");
        assert_eq!(json["entry_problems"][0]["kind"], "missing_file");
        assert_eq!(json["entry_problems"][0]["entry"]["range"], "root:3");
        assert_eq!(json["entry_problems"][0]["entry"]["line"], 10);
        assert_eq!(json["coverage_problems"][0]["range"], "lib/a.ex:3");
    }
}

mod paths_in_the_response {
    use super::*;

    #[test]
    fn paths_are_relative_to_the_current_directory() {
        let tmp = project("");
        let response = run(&tmp.path("proj/lib"));
        assert_eq!(response.excuse_file, "../test-excuses.txt");
        assert_eq!(response.report, "../cover/lcov.info");
        assert_eq!(
            response.coverage_problems,
            vec![uncovered("a.ex:2-3", "a.ex", (2, 3))]
        );
    }

    #[test]
    fn excuse_file_is_found_from_a_deeper_directory() {
        let tmp = project("");
        let cwd = tmp.dir("proj/lib/deep/er");
        let response = run(&cwd);
        assert_eq!(response.excuse_file, "../../../test-excuses.txt");
        assert_eq!(
            response.coverage_problems,
            vec![uncovered("../../a.ex:2-3", "../../a.ex", (2, 3))]
        );
    }

    #[test]
    fn entries_are_reported_relative_to_the_current_directory() {
        let tmp = project(&format!("lib/a.ex:2-3 {OTHER} a reason\n"));
        let response = run(&tmp.path("proj/lib"));
        assert_eq!(
            response.entry_problems,
            vec![EntryProblemReport::Stale {
                entry: entry_ref(6, "a.ex:2-3", "a.ex", (2, 3), OTHER)
            }]
        );
    }

    #[test]
    fn exfile_option_replaces_the_discovery() {
        let tmp = project("");
        tmp.file(
            "proj/lib/custom.txt",
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"../cover/lib.info\"\n+++\n",
        );
        tmp.file(
            "proj/cover/lib.info",
            "SF:a.ex\nDA:1,1\nDA:2,0\nend_of_record\n",
        );
        let options = CheckOptions {
            cwd: tmp.path("proj"),
            exfile: Some("lib/custom.txt".to_string()),
            run_coverage: false,
        };
        let response = run_with(&options).0.expect("check with a file option");
        assert_eq!(response.excuse_file, "lib/custom.txt");
        assert_eq!(response.report, "cover/lib.info");
        assert_eq!(
            response.coverage_problems,
            vec![uncovered("lib/a.ex:2", "lib/a.ex", (2, 2))]
        );
    }

    #[test]
    fn exfile_option_is_relative_to_the_current_directory() {
        let tmp = project("");
        let options = CheckOptions {
            cwd: tmp.path(""),
            exfile: Some("proj/test-excuses.txt".to_string()),
            run_coverage: false,
        };
        let response = run_with(&options).0.expect("check with a file option");
        assert_eq!(response.excuse_file, "proj/test-excuses.txt");
        assert_eq!(response.report, "proj/cover/lcov.info");
        assert_eq!(
            response.coverage_problems,
            vec![uncovered("proj/lib/a.ex:2-3", "proj/lib/a.ex", (2, 3))]
        );
    }

    #[test]
    fn exfile_option_may_be_absolute() {
        let tmp = project("");
        let options = CheckOptions {
            cwd: tmp.dir("elsewhere"),
            exfile: Some(tmp.path("proj/test-excuses.txt")),
            run_coverage: false,
        };
        let response = run_with(&options).0.expect("check with a file option");
        assert_eq!(response.excuse_file, "../proj/test-excuses.txt");
        assert_eq!(
            response.coverage_problems,
            vec![uncovered(
                "../proj/lib/a.ex:2-3",
                "../proj/lib/a.ex",
                (2, 3)
            )]
        );
    }

    #[test]
    fn single_line_ranges_are_written_with_one_number() {
        let tmp = project(&format!(
            "lib/a.ex:3 {} a reason\n",
            hash_of(SOURCE, (3, 3))
        ));
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response.coverage_problems,
            vec![uncovered("lib/a.ex:2", "lib/a.ex", (2, 2))]
        );
    }

    #[test]
    fn range_is_quoted_when_its_path_needs_it() {
        let tmp = TestDir::new();
        tmp.file("proj/docs/my file.ex", "x\na\n");
        tmp.file(
            "proj/cover/lcov.info",
            "SF:docs/my file.ex\nDA:1,0\nDA:2,1\nend_of_record\n",
        );
        tmp.file(
            "proj/test-excuses.txt",
            format!("{FRONTMATTER}\"docs/my file.ex\":2 {A} a reason\n"),
        );
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response.coverage_problems,
            vec![
                uncovered("\"docs/my file.ex\":1", "docs/my file.ex", (1, 1)),
                ExcusedCovered {
                    entry: entry_ref(6, "\"docs/my file.ex\":2", "docs/my file.ex", (2, 2), A),
                    covered: vec![2],
                },
            ]
        );
    }

    #[test]
    fn entry_paths_are_reported_resolved() {
        let tmp = project(&format!("./lib/../lib//a.ex:2-3 {OTHER} a reason\n"));
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response.entry_problems,
            vec![EntryProblemReport::Stale {
                entry: entry_ref(6, "lib/a.ex:2-3", "lib/a.ex", (2, 3), OTHER)
            }]
        );
    }
}

mod entry_problems {
    use super::*;

    #[test]
    fn stale_entry_excuses_nothing() {
        let tmp = project(&format!("lib/a.ex:2-3 {OTHER} a reason\n"));
        let response = run(&tmp.path("proj"));
        assert_eq!(response.status, Status::ProblemsFound);
        assert_eq!(
            response.entry_problems,
            vec![EntryProblemReport::Stale {
                entry: entry_ref(6, "lib/a.ex:2-3", "lib/a.ex", (2, 3), OTHER)
            }]
        );
        assert_eq!(
            response.coverage_problems,
            vec![uncovered("lib/a.ex:2-3", "lib/a.ex", (2, 3))]
        );
        assert_eq!(
            response.lines,
            LineCounts {
                covered: 2,
                excused: 0,
                unexcused: 2
            }
        );
    }

    #[test]
    fn entry_past_the_end_of_its_file() {
        let tmp = project(&format!("lib/a.ex:3-9 {A_B} a reason\n"));
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response.entry_problems,
            vec![EntryProblemReport::PastEndOfFile {
                entry: entry_ref(6, "lib/a.ex:3-9", "lib/a.ex", (3, 9), A_B),
                file_lines: 4,
            }]
        );
        assert_eq!(
            response.coverage_problems,
            vec![uncovered("lib/a.ex:2-3", "lib/a.ex", (2, 3))]
        );
    }

    #[test]
    fn entry_on_a_missing_file() {
        let tmp = project(&format!("lib/gone.ex:1 {A} a reason\n"));
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response.entry_problems,
            vec![EntryProblemReport::MissingFile {
                entry: entry_ref(6, "lib/gone.ex:1", "lib/gone.ex", (1, 1), A)
            }]
        );
    }

    #[test]
    fn entry_on_a_directory() {
        let tmp = project(&format!("lib:1 {A} a reason\n"));
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response.entry_problems,
            vec![EntryProblemReport::NotAFile {
                entry: entry_ref(6, "lib:1", "lib", (1, 1), A)
            }]
        );
    }

    #[test]
    fn entry_outside_the_directory_of_the_excuse_file() {
        let tmp = project(&format!("../other/a.ex:1 {A} a reason\n"));
        tmp.file("other/a.ex", "a\n");
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response.entry_problems,
            vec![EntryProblemReport::OutsideRoot {
                entry: entry_ref(6, "../other/a.ex:1", "../other/a.ex", (1, 1), A)
            }]
        );
    }

    #[test]
    fn overlapping_entries_name_the_other_by_its_line_and_range() {
        let tmp = project(&format!(
            "lib/a.ex:2-3 {A_B} a reason\n# again\nlib/a.ex:2 {A} a reason\n"
        ));
        let response = run(&tmp.path("proj"));
        assert_eq!(response.status, Status::ProblemsFound);
        assert_eq!(
            response.entry_problems,
            vec![EntryProblemReport::Overlap {
                entry: entry_ref(6, "lib/a.ex:2-3", "lib/a.ex", (2, 3), A_B),
                other: OtherEntry {
                    line: 8,
                    range: "lib/a.ex:2".to_string(),
                },
            }]
        );
        assert_eq!(response.coverage_problems, vec![]);
        assert_eq!(response.lines.excused, 2);
    }

    #[test]
    fn entry_lines_count_blank_and_comment_lines() {
        let tmp = project(&format!(
            "\n# first\n\nlib/a.ex:2 {OTHER} a reason\n\n# second\n# more\nlib/a.ex:3 {OTHER} a reason\n"
        ));
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response.entry_problems,
            vec![
                EntryProblemReport::Stale {
                    entry: entry_ref(9, "lib/a.ex:2", "lib/a.ex", (2, 2), OTHER)
                },
                EntryProblemReport::Stale {
                    entry: entry_ref(13, "lib/a.ex:3", "lib/a.ex", (3, 3), OTHER)
                },
            ]
        );
    }

    #[test]
    fn reason_and_hash_are_reported_as_written() {
        let tmp = project(&format!(
            "lib/a.ex:2-3 {OTHER} Defensive clause, never reached: see #12\n"
        ));
        let response = run(&tmp.path("proj"));
        match &response.entry_problems[..] {
            [EntryProblemReport::Stale { entry }] => {
                assert_eq!(entry.reason, "Defensive clause, never reached: see #12");
                assert_eq!(entry.hash, OTHER);
            }
            other => panic!("expected one stale entry, got {other:?}"),
        }
    }

    #[test]
    fn problems_keep_the_order_of_the_entries() {
        let tmp = project(&format!(
            "lib/gone.ex:1 {A} a reason\nlib/a.ex:2 {OTHER} a reason\nlib:1 {A} a reason\n"
        ));
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response.entry_problems,
            vec![
                EntryProblemReport::MissingFile {
                    entry: entry_ref(6, "lib/gone.ex:1", "lib/gone.ex", (1, 1), A)
                },
                EntryProblemReport::Stale {
                    entry: entry_ref(7, "lib/a.ex:2", "lib/a.ex", (2, 2), OTHER)
                },
                EntryProblemReport::NotAFile {
                    entry: entry_ref(8, "lib:1", "lib", (1, 1), A)
                },
            ]
        );
    }
}

mod coverage_problems {
    use super::*;

    #[test]
    fn uncovered_block_without_entry() {
        let tmp = project("");
        let response = run(&tmp.path("proj"));
        assert_eq!(response.status, Status::ProblemsFound);
        assert_eq!(response.entry_problems, vec![]);
        assert_eq!(
            response.coverage_problems,
            vec![uncovered("lib/a.ex:2-3", "lib/a.ex", (2, 3))]
        );
        assert_eq!(
            response.lines,
            LineCounts {
                covered: 2,
                excused: 0,
                unexcused: 2
            }
        );
    }

    #[test]
    fn entry_holding_a_covered_line() {
        let tmp = project(&format!(
            "lib/a.ex:1-3 {} a reason\n",
            hash_of(SOURCE, (1, 3))
        ));
        let response = run(&tmp.path("proj"));
        assert_eq!(response.status, Status::ProblemsFound);
        assert_eq!(
            response.coverage_problems,
            vec![ExcusedCovered {
                entry: entry_ref(
                    6,
                    "lib/a.ex:1-3",
                    "lib/a.ex",
                    (1, 3),
                    &hash_of(SOURCE, (1, 3))
                ),
                covered: vec![1],
            }]
        );
        assert_eq!(response.lines.excused, 2);
    }

    #[test]
    fn entry_with_nothing_to_excuse() {
        let tmp = project(&format!(
            "lib/a.ex:2-3 {A_B} a reason\nlib/b.ex:1 {A} a reason\n"
        ));
        tmp.file("proj/lib/b.ex", "a\n");
        let response = run(&tmp.path("proj"));
        assert_eq!(response.entry_problems, vec![]);
        assert_eq!(
            response.coverage_problems,
            vec![NothingToExcuse {
                entry: entry_ref(7, "lib/b.ex:1", "lib/b.ex", (1, 1), A)
            }]
        );
    }

    #[test]
    fn coverage_problems_name_the_right_entry_when_others_are_set_aside() {
        let tmp = project(&format!(
            "lib/gone.ex:1 {A} a reason\nlib/a.ex:2 {OTHER} a reason\nlib/a.ex:3-4 {} a reason\n",
            hash_of(SOURCE, (3, 4))
        ));
        let response = run(&tmp.path("proj"));
        assert_eq!(
            response.coverage_problems,
            vec![
                uncovered("lib/a.ex:2", "lib/a.ex", (2, 2)),
                ExcusedCovered {
                    entry: entry_ref(
                        8,
                        "lib/a.ex:3-4",
                        "lib/a.ex",
                        (3, 4),
                        &hash_of(SOURCE, (3, 4))
                    ),
                    covered: vec![4],
                },
            ]
        );
    }

    #[test]
    fn files_of_the_report_outside_the_directory_are_ignored() {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "x\n");
        tmp.file("deps/x.ex", "x\n");
        tmp.file(
            "proj/cover/lcov.info",
            "SF:../deps/x.ex\nDA:1,0\nend_of_record\nSF:lib/a.ex\nDA:1,1\nend_of_record\n",
        );
        tmp.file("proj/test-excuses.txt", FRONTMATTER);
        let response = run(&tmp.path("proj"));
        assert_eq!(response.status, Status::Ok);
        assert_eq!(
            response.lines,
            LineCounts {
                covered: 1,
                excused: 0,
                unexcused: 0
            }
        );
    }
}

mod warnings {
    use super::*;

    fn project_with_frontmatter(frontmatter: &str) -> TestDir {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "x\n");
        tmp.file("proj/lcov.info", "SF:lib/a.ex\nDA:1,1\nend_of_record\n");
        tmp.file("proj/test-excuses.txt", frontmatter);
        tmp
    }

    fn unknown(key: &str) -> Warning {
        Warning::UnknownFrontmatterKey {
            key: key.to_string(),
        }
    }

    #[test]
    fn no_warning_for_known_keys() {
        let tmp = project_with_frontmatter(
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"lcov.info\"\nmax_entry_problems_shown = 3\n+++\n",
        );
        let (result, warnings) = run_with(&options(&tmp.path("proj")));
        assert!(result.is_ok());
        assert_eq!(warnings, vec![]);
    }

    #[test]
    fn unknown_keys_are_warned_in_file_order() {
        let tmp = project_with_frontmatter(
            "+++\nzeta = 1\nversion = 2\nformat = \"lcov\"\nalpha = \"x\"\nreport = \"lcov.info\"\n+++\n",
        );
        let (result, warnings) = run_with(&options(&tmp.path("proj")));
        assert_eq!(result.expect("check").status, Status::Ok);
        assert_eq!(warnings, vec![unknown("zeta"), unknown("alpha")]);
    }

    #[test]
    fn warnings_are_sent_before_a_report_error() {
        let tmp = project_with_frontmatter("+++\nversion = 2\ncolour = true\n+++\n");
        let (result, warnings) = run_with(&options(&tmp.path("proj")));
        assert!(matches!(
            result,
            Err(Error::Report(ReportError::NotConfigured { .. }))
        ));
        assert_eq!(warnings, vec![unknown("colour")]);
    }

    #[test]
    fn warning_message_names_the_key() {
        assert_eq!(
            unknown("colour").to_string(),
            "unknown key `colour` in the frontmatter of the excuse file"
        );
    }
}

mod errors {
    use super::*;

    #[test]
    fn no_excuse_file_above_the_current_directory() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj/lib");
        match error(&options(&cwd)) {
            Error::Discovery(DiscoveryError::NotFound { start }) => assert_eq!(start, cwd),
            other => panic!("expected no excuse file, got {other:?}"),
        }
    }

    #[test]
    fn exfile_option_naming_a_missing_file() {
        let tmp = project("");
        let options = CheckOptions {
            cwd: tmp.path("proj/lib"),
            exfile: Some("custom.txt".to_string()),
            run_coverage: false,
        };
        match error(&options) {
            Error::ExcuseFileMissing { path } => assert_eq!(path, tmp.path("proj/lib/custom.txt")),
            other => panic!("expected a missing excuse file, got {other:?}"),
        }
    }

    #[test]
    fn exfile_option_naming_a_directory() {
        let tmp = project("");
        let options = CheckOptions {
            cwd: tmp.path("proj"),
            exfile: Some("lib".to_string()),
            run_coverage: false,
        };
        match error(&options) {
            Error::ExcuseFileUnreadable { path, .. } => assert_eq!(path, tmp.path("proj/lib")),
            other => panic!("expected an unreadable excuse file, got {other:?}"),
        }
    }

    #[test]
    fn excuse_file_that_cannot_be_read() {
        let tmp = project("");
        let file = tmp.path("proj/test-excuses.txt");
        let _locked = Locked::new(&file);
        let result = run_with(&options(&tmp.path("proj"))).0;
        if std::fs::read(&file).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match result {
            Err(Error::ExcuseFileUnreadable { path, source }) => {
                assert_eq!(path, file);
                assert_eq!(source.kind(), std::io::ErrorKind::PermissionDenied);
            }
            other => panic!("expected an unreadable excuse file, got {other:?}"),
        }
    }

    #[test]
    fn invalid_excuse_file() {
        let tmp = project("lib/a.ex:2-3 nothash a reason\nlib/a.ex:0 a1b2c3d4e5f6 r\n");
        match error(&options(&tmp.path("proj/lib"))) {
            Error::ExcuseFileInvalid { path, source } => {
                assert_eq!(path, tmp.path("proj/test-excuses.txt"));
                match source {
                    DocumentError::InvalidLines(lines) => {
                        let numbers: Vec<u32> = lines.iter().map(|line| line.line).collect();
                        assert_eq!(numbers, vec![6, 7]);
                    }
                    other => panic!("expected invalid lines, got {other:?}"),
                }
            }
            other => panic!("expected an invalid excuse file, got {other:?}"),
        }
    }

    #[test]
    fn excuse_file_that_is_not_utf8() {
        let tmp = project("");
        tmp.file("proj/test-excuses.txt", b"+++\nversion = 2\n+++\n\xff\n");
        match error(&options(&tmp.path("proj"))) {
            Error::ExcuseFileInvalid {
                source: DocumentError::NotUtf8,
                ..
            } => {}
            other => panic!("expected an invalid excuse file, got {other:?}"),
        }
    }

    #[test]
    fn invalid_excuse_file_is_reported_before_the_report() {
        let tmp = TestDir::new();
        tmp.file(
            "proj/test-excuses.txt",
            "+++\nversion = 2\n+++\nnot an entry\n",
        );
        assert!(matches!(
            error(&options(&tmp.path("proj"))),
            Error::ExcuseFileInvalid { .. }
        ));
    }

    #[test]
    fn report_not_configured() {
        let tmp = TestDir::new();
        tmp.file("proj/test-excuses.txt", "+++\nversion = 2\n+++\n");
        match error(&options(&tmp.path("proj"))) {
            Error::Report(ReportError::NotConfigured {
                missing_format,
                missing_report,
            }) => assert_eq!((missing_format, missing_report), (true, true)),
            other => panic!("expected a configuration error, got {other:?}"),
        }
    }

    #[test]
    fn report_not_found() {
        let tmp = project("");
        std::fs::remove_file(tmp.path("proj/cover/lcov.info")).expect("removing the report");
        match error(&options(&tmp.path("proj/lib"))) {
            Error::Report(ReportError::NotFound { path }) => {
                assert_eq!(path, tmp.path("proj/cover/lcov.info"))
            }
            other => panic!("expected a missing report, got {other:?}"),
        }
    }

    #[test]
    fn report_error_is_reported_before_the_entries_are_checked() {
        let tmp = project(&format!("lib/a.ex:2-3 {A_B} a reason\n"));
        std::fs::remove_file(tmp.path("proj/cover/lcov.info")).expect("removing the report");
        let source = tmp.path("proj/lib/a.ex");
        let _locked = Locked::new(&source);
        assert!(matches!(
            error(&options(&tmp.path("proj"))),
            Error::Report(ReportError::NotFound { .. })
        ));
    }

    #[test]
    fn source_of_an_entry_that_cannot_be_read() {
        let tmp = project(&format!("lib/a.ex:2-3 {A_B} a reason\n"));
        let source = tmp.path("proj/lib/a.ex");
        let _locked = Locked::new(&source);
        let result = run_with(&options(&tmp.path("proj"))).0;
        if std::fs::read(&source).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match result {
            Err(Error::Source(EntryCheckError::Unreadable { path, .. })) => {
                assert_eq!(path, source)
            }
            other => panic!("expected an unreadable source, got {other:?}"),
        }
    }
}

mod json {
    use super::*;
    use serde_json::{Value, json};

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

    fn encoded(response: &CheckResponse) -> Value {
        serde_json::to_value(response).expect("encoding a response")
    }

    fn entry() -> EntryRef {
        entry_ref(12, "lib/a.ex:10-14", "lib/a.ex", (10, 14), A)
    }

    fn entry_json() -> Value {
        json!({
            "line": 12,
            "range": "lib/a.ex:10-14",
            "path": "lib/a.ex",
            "start": 10,
            "end": 14,
            "hash": "e6c632b61e96",
            "reason": "a reason",
        })
    }

    fn entry_problem_json(problem: EntryProblemReport) -> Value {
        encoded(&response(vec![problem], vec![]))["entry_problems"][0].clone()
    }

    fn coverage_problem_json(problem: CoverageProblemReport) -> Value {
        encoded(&response(vec![], vec![problem]))["coverage_problems"][0].clone()
    }

    #[test]
    fn response_without_problems() {
        assert_eq!(
            encoded(&response(vec![], vec![])),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "report": "cover/lcov.info",
                "lines": {"covered": 950, "excused": 40, "unexcused": 10},
                "entry_problems": [],
                "coverage_problems": [],
            })
        );
    }

    #[test]
    fn keys_are_written_in_a_fixed_order() {
        assert_eq!(
            serde_json::to_string(&response(vec![], vec![])).expect("encoding a response"),
            "{\"status\":\"ok\",\"excuse_file\":\"test-excuses.txt\",\"report\":\"cover/lcov.info\",\"lines\":{\"covered\":950,\"excused\":40,\"unexcused\":10},\"entry_problems\":[],\"coverage_problems\":[]}"
        );
    }

    #[test]
    fn keys_of_a_problem_are_written_in_a_fixed_order() {
        let text = serde_json::to_string(&response(
            vec![EntryProblemReport::Overlap {
                entry: entry(),
                other: OtherEntry {
                    line: 15,
                    range: "lib/a.ex:12".to_string(),
                },
            }],
            vec![uncovered("lib/a.ex:20-22", "lib/a.ex", (20, 22))],
        ))
        .expect("encoding a response");
        assert!(
            text.contains("\"entry_problems\":[{\"kind\":\"overlap\",\"entry\":{\"line\":12,\"range\":\"lib/a.ex:10-14\",\"path\":\"lib/a.ex\",\"start\":10,\"end\":14,\"hash\":\"e6c632b61e96\",\"reason\":\"a reason\"},\"other\":{\"line\":15,\"range\":\"lib/a.ex:12\"}}]"),
            "{text}"
        );
        assert!(
            text.contains("\"coverage_problems\":[{\"kind\":\"uncovered\",\"range\":\"lib/a.ex:20-22\",\"path\":\"lib/a.ex\",\"start\":20,\"end\":22}]"),
            "{text}"
        );
    }

    #[test]
    fn status_with_problems() {
        let with_entry_problem =
            response(vec![EntryProblemReport::Stale { entry: entry() }], vec![]);
        assert_eq!(encoded(&with_entry_problem)["status"], "problems_found");
    }

    #[test]
    fn limits_are_left_out() {
        let value = encoded(&response(vec![], vec![]));
        let keys: Vec<&String> = value.as_object().expect("an object").keys().collect();
        assert_eq!(keys.len(), 6);
        assert!(value.get("max_entry_problems_shown").is_none());
        assert!(value.get("max_coverage_problems_shown").is_none());
    }

    #[test]
    fn entry_problems_with_only_an_entry() {
        let cases = [
            (
                EntryProblemReport::OutsideRoot { entry: entry() },
                "outside_root",
            ),
            (
                EntryProblemReport::MissingFile { entry: entry() },
                "missing_file",
            ),
            (
                EntryProblemReport::NotAFile { entry: entry() },
                "not_a_file",
            ),
            (EntryProblemReport::Stale { entry: entry() }, "stale"),
        ];
        for (problem, kind) in cases {
            assert_eq!(
                entry_problem_json(problem),
                json!({"kind": kind, "entry": entry_json()})
            );
        }
    }

    #[test]
    fn past_end_of_file_carries_the_lines_of_the_file() {
        assert_eq!(
            entry_problem_json(EntryProblemReport::PastEndOfFile {
                entry: entry(),
                file_lines: 9,
            }),
            json!({"kind": "past_end_of_file", "entry": entry_json(), "file_lines": 9})
        );
    }

    #[test]
    fn overlap_names_the_other_entry_by_line_and_range() {
        assert_eq!(
            entry_problem_json(EntryProblemReport::Overlap {
                entry: entry(),
                other: OtherEntry {
                    line: 15,
                    range: "lib/a.ex:12".to_string(),
                },
            }),
            json!({
                "kind": "overlap",
                "entry": entry_json(),
                "other": {"line": 15, "range": "lib/a.ex:12"},
            })
        );
    }

    #[test]
    fn uncovered_block() {
        assert_eq!(
            coverage_problem_json(uncovered("lib/a.ex:20-22", "lib/a.ex", (20, 22))),
            json!({
                "kind": "uncovered",
                "range": "lib/a.ex:20-22",
                "path": "lib/a.ex",
                "start": 20,
                "end": 22,
            })
        );
        assert_eq!(
            coverage_problem_json(uncovered("lib/a.ex:7", "lib/a.ex", (7, 7))),
            json!({
                "kind": "uncovered",
                "range": "lib/a.ex:7",
                "path": "lib/a.ex",
                "start": 7,
                "end": 7,
            })
        );
    }

    #[test]
    fn entry_holding_covered_lines() {
        assert_eq!(
            coverage_problem_json(ExcusedCovered {
                entry: entry(),
                covered: vec![10, 12, 14],
            }),
            json!({"kind": "excused_covered", "entry": entry_json(), "covered": [10, 12, 14]})
        );
    }

    #[test]
    fn entry_with_nothing_to_excuse() {
        assert_eq!(
            coverage_problem_json(NothingToExcuse { entry: entry() }),
            json!({"kind": "nothing_to_excuse", "entry": entry_json()})
        );
    }

    #[test]
    fn problems_keep_their_order() {
        let value = encoded(&response(
            vec![
                EntryProblemReport::Stale { entry: entry() },
                EntryProblemReport::MissingFile { entry: entry() },
                EntryProblemReport::Stale { entry: entry() },
            ],
            vec![
                uncovered("lib/b.ex:1", "lib/b.ex", (1, 1)),
                NothingToExcuse { entry: entry() },
                uncovered("lib/a.ex:1", "lib/a.ex", (1, 1)),
            ],
        ));
        let kinds = |list: &str| -> Vec<String> {
            value[list]
                .as_array()
                .expect("a list")
                .iter()
                .map(|problem| problem["kind"].as_str().expect("a kind").to_string())
                .collect()
        };
        assert_eq!(kinds("entry_problems"), ["stale", "missing_file", "stale"]);
        assert_eq!(
            kinds("coverage_problems"),
            ["uncovered", "nothing_to_excuse", "uncovered"]
        );
        assert_eq!(value["coverage_problems"][0]["path"], "lib/b.ex");
    }

    #[test]
    fn quotes_unicode_and_control_characters_are_escaped() {
        let problem = uncovered(
            "\"docs/my \\\"file\\\" été.ex\":3",
            "docs/my \"file\" été.ex",
            (3, 3),
        );
        let text = serde_json::to_string(&response(vec![], vec![problem.clone()]))
            .expect("encoding a response");
        let decoded: Value = serde_json::from_str(&text).expect("decoding the response");
        assert_eq!(
            decoded["coverage_problems"][0]["path"],
            "docs/my \"file\" été.ex"
        );
        assert_eq!(
            decoded["coverage_problems"][0]["range"],
            "\"docs/my \\\"file\\\" été.ex\":3"
        );

        let mut entry = entry();
        entry.reason = "tab\there, quote \" and backslash \\".to_string();
        let value = entry_problem_json(EntryProblemReport::Stale { entry });
        assert_eq!(
            value["entry"]["reason"],
            "tab\there, quote \" and backslash \\"
        );
    }

    #[test]
    fn largest_numbers() {
        let mut big = response(
            vec![EntryProblemReport::PastEndOfFile {
                entry: entry_ref(u32::MAX, "a.ex:1-4294967295", "a.ex", (1, u32::MAX), A),
                file_lines: u32::MAX,
            }],
            vec![],
        );
        big.lines.covered = 5_000_000_000;
        let value = encoded(&big);
        assert_eq!(value["lines"]["covered"], 5_000_000_000u64);
        assert_eq!(value["entry_problems"][0]["file_lines"], 4_294_967_295u32);
        assert_eq!(value["entry_problems"][0]["entry"]["end"], 4_294_967_295u32);
        assert_eq!(
            value["entry_problems"][0]["entry"]["line"],
            4_294_967_295u32
        );
    }

    #[test]
    fn response_of_a_real_check() {
        let tmp = project(&format!("lib/a.ex:2 {OTHER} a reason\n"));
        let value = encoded(&run(&tmp.path("proj")));
        assert_eq!(
            value,
            json!({
                "status": "problems_found",
                "excuse_file": "test-excuses.txt",
                "report": "cover/lcov.info",
                "lines": {"covered": 2, "excused": 0, "unexcused": 2},
                "entry_problems": [{
                    "kind": "stale",
                    "entry": {
                        "line": 6,
                        "range": "lib/a.ex:2",
                        "path": "lib/a.ex",
                        "start": 2,
                        "end": 2,
                        "hash": OTHER,
                        "reason": "a reason",
                    },
                }],
                "coverage_problems": [{
                    "kind": "uncovered",
                    "range": "lib/a.ex:2-3",
                    "path": "lib/a.ex",
                    "start": 2,
                    "end": 3,
                }],
            })
        );
    }
}

mod run_coverage {
    use super::*;
    use std::fs;
    use std::time::{Duration, Instant, SystemTime};

    // Copies the report the test prepared in `lcov.src` to the configured path.
    const WRITE_REPORT: &str = "mkdir -p cover && cp lcov.src cover/lcov.info";

    fn frontmatter(command: &str) -> String {
        let escaped = command
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n");
        format!(
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\ncoverage_command = \"{escaped}\"\n+++\n"
        )
    }

    // A project without a report: its coverage command is expected to write it.
    fn coverage_project(command: &str) -> TestDir {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", SOURCE);
        tmp.file("proj/lcov.src", REPORT);
        tmp.file("proj/test-excuses.txt", frontmatter(command));
        tmp
    }

    // Writes the report with a modification time far in the past, so a rewrite
    // within the same clock tick still changes it.
    fn old_report(tmp: &TestDir) -> String {
        let path = tmp.file("proj/cover/lcov.info", REPORT);
        fs::File::options()
            .write(true)
            .open(&path)
            .expect("opening the report")
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(946_684_800))
            .expect("setting the modification time");
        path
    }

    fn coverage_options(cwd: &str) -> CheckOptions {
        CheckOptions {
            cwd: cwd.to_string(),
            exfile: None,
            run_coverage: true,
        }
    }

    struct Run {
        result: Result<CheckResponse, Error>,
        notices: Vec<Notice>,
    }

    fn run_coverage(options: &CheckOptions) -> Run {
        let mut notices = Vec::new();
        let result = check(options, &mut |notice| notices.push(notice));
        Run { result, notices }
    }

    fn response_of(run: Run) -> CheckResponse {
        match run.result {
            Ok(response) => response,
            Err(err) => panic!("check failed: {err:?}"),
        }
    }

    fn error_of(run: Run) -> Error {
        match run.result {
            Err(err) => err,
            Ok(response) => panic!("expected an error, got {response:?}"),
        }
    }

    fn started(command: &str) -> Notice {
        Notice::CoverageCommandStarted {
            command: command.to_string(),
        }
    }

    fn exists(path: &str) -> bool {
        fs::exists(path).expect("looking at the path")
    }

    // Returns the end of the output the error carries.
    fn assert_failed(
        error: Error,
        exit_code: Option<i32>,
        signal: Option<i32>,
        command: &str,
    ) -> Option<String> {
        match error {
            Error::CoverageCommandFailed {
                command: reported,
                exit_code: reported_code,
                signal: reported_signal,
                source,
                output,
            } => {
                assert_eq!(reported, command);
                assert_eq!(reported_code, exit_code, "exit code of {command:?}");
                assert_eq!(reported_signal, signal, "signal of {command:?}");
                assert!(source.is_none(), "{source:?}");
                output
            }
            other => panic!("expected a failed command, got {other:?}"),
        }
    }

    // Returns the end of the output the error carries.
    fn assert_not_updated(error: Error, path: &str) -> Option<String> {
        match error {
            Error::CoverageReportNotUpdated {
                path: reported,
                output,
            } => {
                assert_eq!(reported, path);
                output
            }
            other => panic!("expected a report not updated, got {other:?}"),
        }
    }

    fn failed_output(command: &str, exit_code: i32) -> Option<String> {
        let tmp = coverage_project(command);
        let run = run_coverage(&coverage_options(&tmp.path("proj")));
        assert_failed(error_of(run), Some(exit_code), None, command)
    }

    mod running {
        use super::*;

        #[test]
        fn the_report_the_command_writes_is_checked() {
            let tmp = coverage_project(WRITE_REPORT);
            let cwd = tmp.path("proj");
            let response = response_of(run_coverage(&coverage_options(&cwd)));
            assert_eq!(response.status, Status::ProblemsFound);
            assert_eq!(
                response.coverage_problems,
                vec![uncovered("lib/a.ex:2-3", "lib/a.ex", (2, 3))]
            );
            assert_eq!(read_report(&tmp), REPORT);
            assert_eq!(response, run(&cwd));
        }

        fn read_report(tmp: &TestDir) -> String {
            fs::read_to_string(tmp.path("proj/cover/lcov.info")).expect("reading the report")
        }

        #[test]
        fn a_passing_check() {
            let tmp = coverage_project(WRITE_REPORT);
            tmp.file(
                "proj/test-excuses.txt",
                format!("{}lib/a.ex:2-3 {A_B} a reason\n", frontmatter(WRITE_REPORT)),
            );
            let response = response_of(run_coverage(&coverage_options(&tmp.path("proj"))));
            assert_eq!(response.status, Status::Ok);
            assert_eq!(response.coverage_problems, vec![]);
        }

        #[test]
        fn without_the_option_the_command_does_not_run() {
            let tmp = coverage_project("touch ran");
            old_report(&tmp);
            let options = CheckOptions {
                run_coverage: false,
                ..coverage_options(&tmp.path("proj"))
            };
            let run = run_coverage(&options);
            assert_eq!(run.notices, vec![]);
            response_of(run);
            assert!(!exists(&tmp.path("proj/ran")));
        }

        #[test]
        fn runs_from_the_directory_of_the_excuse_file() {
            let command = format!("pwd -P > where.txt && {WRITE_REPORT}");
            let tmp = coverage_project(&command);
            response_of(run_coverage(&coverage_options(&tmp.dir("proj/lib"))));
            assert_eq!(
                fs::read_to_string(tmp.path("proj/where.txt")).expect("reading where.txt"),
                format!("{}\n", tmp.path("proj"))
            );
        }

        #[test]
        fn runs_from_the_directory_of_the_exfile_option() {
            let tmp = TestDir::new();
            tmp.file("proj/sub/lib/a.ex", SOURCE);
            tmp.file("proj/sub/lcov.src", REPORT);
            tmp.file(
                "proj/sub/excuses.txt",
                frontmatter(&format!("pwd -P > where.txt && {WRITE_REPORT}")),
            );
            let options = CheckOptions {
                exfile: Some("sub/excuses.txt".to_string()),
                ..coverage_options(&tmp.path("proj"))
            };
            let response = response_of(run_coverage(&options));
            assert_eq!(response.report, "sub/cover/lcov.info");
            assert_eq!(
                fs::read_to_string(tmp.path("proj/sub/where.txt")).expect("reading where.txt"),
                format!("{}\n", tmp.path("proj/sub"))
            );
        }

        #[test]
        fn shell_syntax_is_interpreted_by_sh() {
            let command = "cd lib && cd .. && (mkdir -p cover; cp lcov.src \"cover/lcov.info\") && [ -n \"$PATH\" ]";
            let tmp = coverage_project(command);
            response_of(run_coverage(&coverage_options(&tmp.path("proj"))));
        }

        #[test]
        fn stdin_is_closed() {
            let tmp = coverage_project(&format!("cat > stdin.txt && {WRITE_REPORT}"));
            response_of(run_coverage(&coverage_options(&tmp.path("proj"))));
            assert_eq!(
                fs::read_to_string(tmp.path("proj/stdin.txt")).expect("reading stdin.txt"),
                ""
            );
        }

        #[test]
        fn a_command_writing_megabytes() {
            let command = format!(
                "head -c 1048576 /dev/zero; head -c 1048576 /dev/zero >&2; seq 1 100000; {WRITE_REPORT}"
            );
            let tmp = coverage_project(&command);
            response_of(run_coverage(&coverage_options(&tmp.path("proj"))));
        }

        #[test]
        fn processes_left_running_are_not_waited_for() {
            let command = format!("echo before; sleep 10 & {WRITE_REPORT}; echo after");
            let tmp = coverage_project(&command);
            let start = Instant::now();
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "check waited {:?}",
                start.elapsed()
            );
            response_of(run);
        }

        #[test]
        fn processes_left_running_by_a_failing_command_are_not_waited_for() {
            let command = "echo before; sleep 10 & echo after; exit 1";
            let tmp = coverage_project(command);
            let start = Instant::now();
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "check waited {:?}",
                start.elapsed()
            );
            assert_eq!(
                assert_failed(error_of(run), Some(1), None, command),
                Some("before\nafter".to_string())
            );
        }
    }

    mod notices {
        use super::*;

        #[test]
        fn the_start_of_the_command_is_notified() {
            let tmp = coverage_project(WRITE_REPORT);
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_eq!(run.notices, vec![started(WRITE_REPORT)]);
            response_of(run);
        }

        #[test]
        fn the_start_of_a_failing_command_is_notified() {
            let tmp = coverage_project("exit 3");
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_eq!(run.notices, vec![started("exit 3")]);
            assert_failed(error_of(run), Some(3), None, "exit 3");
        }

        #[test]
        fn the_start_is_notified_before_the_command_runs() {
            let command = format!("touch ran; {WRITE_REPORT}");
            let tmp = coverage_project(&command);
            let marker = tmp.path("proj/ran");
            let mut ran_before_a_notice = Vec::new();
            let result = check(&coverage_options(&tmp.path("proj")), &mut |notice| {
                ran_before_a_notice.push((notice, exists(&marker)))
            });
            result.expect("a check");
            assert_eq!(ran_before_a_notice, vec![(started(&command), false)]);
            assert!(exists(&marker));
        }

        #[test]
        fn a_command_spanning_lines_is_notified_as_written() {
            let command = format!("echo one\n{WRITE_REPORT}");
            let tmp = coverage_project(&command);
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_eq!(run.notices, vec![started(&command)]);
            response_of(run);
        }

        #[test]
        fn warnings_come_before_the_start() {
            let tmp = coverage_project("touch ran; exit 1");
            tmp.file(
                "proj/test-excuses.txt",
                "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n\
                 coverage_command = \"touch ran; exit 1\"\nfoo = 1\n+++\n",
            );
            let marker = tmp.path("proj/ran");
            let mut ran_before_a_notice = Vec::new();
            let result = check(&coverage_options(&tmp.path("proj")), &mut |notice| {
                ran_before_a_notice.push((notice, exists(&marker)))
            });
            assert_failed(
                result.expect_err("a failed command"),
                Some(1),
                None,
                "touch ran; exit 1",
            );
            assert_eq!(
                ran_before_a_notice,
                vec![
                    (
                        Notice::Warning(Warning::UnknownFrontmatterKey {
                            key: "foo".to_string()
                        }),
                        false
                    ),
                    (started("touch ran; exit 1"), false),
                ]
            );
            assert!(exists(&marker));
        }

        #[test]
        fn a_check_without_the_option_only_sends_warnings() {
            let tmp = project("");
            tmp.file(
                "proj/test-excuses.txt",
                "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\nfoo = 1\n+++\n",
            );
            let run = run_coverage(&CheckOptions {
                run_coverage: false,
                ..coverage_options(&tmp.path("proj"))
            });
            assert_eq!(
                run.notices,
                vec![Notice::Warning(Warning::UnknownFrontmatterKey {
                    key: "foo".to_string()
                })]
            );
            response_of(run);
        }
    }

    mod output {
        use super::*;

        #[test]
        fn a_failing_command_carries_the_end_of_its_output() {
            assert_eq!(
                failed_output("echo 1 test failed; echo details >&2; exit 1", 1),
                Some("1 test failed\ndetails".to_string())
            );
        }

        #[test]
        fn stdout_and_stderr_in_the_order_they_are_written() {
            assert_eq!(
                failed_output("echo out; echo err >&2; echo out2; exit 1", 1),
                Some("out\nerr\nout2".to_string())
            );
        }

        #[test]
        fn a_silent_command_has_no_output() {
            assert_eq!(failed_output("exit 1", 1), None);
        }

        #[test]
        fn an_output_of_empty_lines_is_no_output() {
            assert_eq!(failed_output("echo; echo; exit 1", 1), None);
        }

        #[test]
        fn only_the_last_twenty_lines_are_kept() {
            let kept: Vec<String> = (101..=120).map(|n| n.to_string()).collect();
            assert_eq!(
                failed_output("seq 1 120; exit 2", 2),
                Some(format!(
                    "\u{2026} 100 earlier lines left out\n{}",
                    kept.join("\n")
                ))
            );
        }

        #[test]
        fn megabytes_on_both_streams_are_cut_to_their_end() {
            let output = failed_output(
                "head -c 1048576 /dev/zero; head -c 1048576 /dev/zero >&2; exit 1",
                1,
            );
            assert_eq!(
                output,
                Some(format!(
                    "\u{2026} 1 earlier lines left out\n{}",
                    "\0".repeat(4096)
                ))
            );
        }

        #[test]
        fn bytes_that_are_not_utf8_are_replaced() {
            assert_eq!(
                failed_output("printf '\\377\\376\\n'; exit 1", 1),
                Some("\u{fffd}\u{fffd}".to_string())
            );
        }

        #[test]
        fn output_without_a_final_newline() {
            assert_eq!(
                failed_output("printf 'no final newline'; exit 1", 1),
                Some("no final newline".to_string())
            );
        }

        #[test]
        fn a_command_killed_by_a_signal_carries_its_output() {
            let command = "echo dying; kill -9 $$";
            let tmp = coverage_project(command);
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_eq!(
                assert_failed(error_of(run), None, Some(9), command),
                Some("dying".to_string())
            );
        }

        #[test]
        fn output_written_after_the_exit_is_not_kept() {
            assert_eq!(
                failed_output("(sleep 2; echo late) & echo early; exit 1", 1),
                Some("early".to_string())
            );
        }

        #[test]
        fn a_report_not_updated_carries_the_end_of_the_output() {
            let tmp = coverage_project("echo coverage written to other/lcov.info");
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_eq!(
                assert_not_updated(error_of(run), &tmp.path("proj/cover/lcov.info")),
                Some("coverage written to other/lcov.info".to_string())
            );
        }

        #[test]
        fn a_report_not_updated_keeps_the_last_twenty_lines() {
            let tmp = coverage_project("seq 1 21");
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            let kept: Vec<String> = (2..=21).map(|n| n.to_string()).collect();
            assert_eq!(
                assert_not_updated(error_of(run), &tmp.path("proj/cover/lcov.info")),
                Some(format!(
                    "\u{2026} 1 earlier lines left out\n{}",
                    kept.join("\n")
                ))
            );
        }
    }

    mod failures {
        use super::*;

        #[test]
        fn non_zero_exit_codes() {
            for code in [1, 2, 3, 126, 127, 255] {
                let command = format!("{WRITE_REPORT}; exit {code}");
                let tmp = coverage_project(&command);
                let run = run_coverage(&coverage_options(&tmp.path("proj")));
                assert_eq!(
                    assert_failed(error_of(run), Some(code), None, &command),
                    None
                );
            }
        }

        #[test]
        fn command_not_found() {
            let tmp = coverage_project("excuse-no-such-command-for-tests");
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            let output = assert_failed(
                error_of(run),
                Some(127),
                None,
                "excuse-no-such-command-for-tests",
            )
            .expect("the message of sh");
            assert!(
                output.contains("excuse-no-such-command-for-tests"),
                "{output}"
            );
        }

        #[test]
        fn killed_by_a_signal() {
            for (command, signal) in [("kill -9 $$", 9), ("kill -TERM $$", 15)] {
                let tmp = coverage_project(command);
                let run = run_coverage(&coverage_options(&tmp.path("proj")));
                assert_eq!(
                    assert_failed(error_of(run), None, Some(signal), command),
                    None
                );
            }
        }

        #[test]
        fn a_failing_command_is_not_followed_by_the_check() {
            let command = format!("{WRITE_REPORT}; exit 2");
            let tmp = coverage_project(&command);
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_failed(error_of(run), Some(2), None, &command);
            assert!(exists(&tmp.path("proj/cover/lcov.info")));
        }
    }

    mod report_not_updated {
        use super::*;

        #[test]
        fn report_left_untouched() {
            let tmp = coverage_project("true");
            let report = old_report(&tmp);
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_eq!(assert_not_updated(error_of(run), &report), None);
        }

        #[test]
        fn report_missing_after_the_run() {
            let tmp = coverage_project("true");
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_eq!(
                assert_not_updated(error_of(run), &tmp.path("proj/cover/lcov.info")),
                None
            );
        }

        #[test]
        fn report_removed_by_the_command() {
            let tmp = coverage_project("rm cover/lcov.info");
            let report = old_report(&tmp);
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_not_updated(error_of(run), &report);
            assert!(!exists(&report));
        }

        #[test]
        fn path_is_resolved_against_the_excuse_file() {
            let tmp = coverage_project("true");
            let run = run_coverage(&coverage_options(&tmp.dir("proj/lib")));
            assert_not_updated(error_of(run), &tmp.path("proj/cover/lcov.info"));
        }

        #[test]
        fn report_that_cannot_be_looked_at_is_left_to_the_loading_of_the_report() {
            let tmp = coverage_project(&format!("{WRITE_REPORT} && chmod 000 cover"));
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            let _unlock = Locked::new(&tmp.path("proj/cover"));
            match error_of(run) {
                Error::Report(ReportError::Unreadable { path, .. }) => {
                    assert_eq!(path, tmp.path("proj/cover/lcov.info"))
                }
                other => panic!("expected an unreadable report, got {other:?}"),
            }
        }

        #[test]
        fn report_rewritten_with_the_same_content_is_updated() {
            let tmp = coverage_project(WRITE_REPORT);
            old_report(&tmp);
            response_of(run_coverage(&coverage_options(&tmp.path("proj"))));
        }

        #[test]
        fn report_only_touched_is_updated() {
            let tmp = coverage_project("touch cover/lcov.info");
            old_report(&tmp);
            response_of(run_coverage(&coverage_options(&tmp.path("proj"))));
        }
    }

    mod configuration {
        use super::*;

        #[test]
        fn coverage_command_not_configured() {
            let tmp = project("");
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_eq!(run.notices, vec![]);
            match error_of(run) {
                Error::CoverageCommandNotConfigured => {}
                other => panic!("expected no coverage command, got {other:?}"),
            }
        }

        #[test]
        fn report_not_configured_comes_first_and_nothing_runs() {
            let tmp = coverage_project("touch ran");
            tmp.file(
                "proj/test-excuses.txt",
                "+++\nversion = 2\nformat = \"lcov\"\ncoverage_command = \"touch ran\"\n+++\n",
            );
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_eq!(run.notices, vec![]);
            match error_of(run) {
                Error::Report(ReportError::NotConfigured {
                    missing_format: false,
                    missing_report: true,
                }) => {}
                other => panic!("expected no report, got {other:?}"),
            }
            assert!(!exists(&tmp.path("proj/ran")));

            tmp.file(
                "proj/test-excuses.txt",
                "+++\nversion = 2\nreport = \"cover/lcov.info\"\ncoverage_command = \"touch ran\"\n+++\n",
            );
            match error_of(run_coverage(&coverage_options(&tmp.path("proj")))) {
                Error::Report(ReportError::NotConfigured {
                    missing_format: true,
                    missing_report: false,
                }) => {}
                other => panic!("expected no format, got {other:?}"),
            }
            assert!(!exists(&tmp.path("proj/ran")));
        }

        #[test]
        fn report_not_configured_comes_before_the_coverage_command() {
            let tmp = TestDir::new();
            tmp.file("proj/test-excuses.txt", "+++\nversion = 2\n+++\n");
            match error_of(run_coverage(&coverage_options(&tmp.path("proj")))) {
                Error::Report(ReportError::NotConfigured { .. }) => {}
                other => panic!("expected no report, got {other:?}"),
            }
        }

        #[test]
        fn invalid_excuse_file_runs_nothing() {
            let tmp = coverage_project("touch ran");
            tmp.file(
                "proj/test-excuses.txt",
                format!("{}not an entry\n", frontmatter("touch ran")),
            );
            let run = run_coverage(&coverage_options(&tmp.path("proj")));
            assert_eq!(run.notices, vec![]);
            match error_of(run) {
                Error::ExcuseFileInvalid { .. } => {}
                other => panic!("expected an invalid excuse file, got {other:?}"),
            }
            assert!(!exists(&tmp.path("proj/ran")));
        }
    }
}
