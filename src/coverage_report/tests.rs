use super::*;
use crate::coverage_format::CoverageFormat;
use crate::coverage_model::LineState::{Covered, NotInstrumented, Uncovered};
use crate::excuse_frontmatter::{
    DEFAULT_MAX_COVERAGE_PROBLEMS_SHOWN, DEFAULT_MAX_ENTRY_PROBLEMS_SHOWN,
};
use crate::test_support::{Locked, TestDir};
use std::os::unix::fs::symlink;

const HIT: bool = true;
const NOT_HIT: bool = false;

fn file(path: &str, lines: &[(u32, bool)]) -> ReportFile {
    ReportFile {
        path: path.to_string(),
        lines: lines.to_vec(),
    }
}

fn config(format: Option<CoverageFormat>, report: Option<&str>) -> Config {
    Config {
        version: 1,
        format,
        report: report.map(str::to_string),
        max_coverage_problems_shown: DEFAULT_MAX_COVERAGE_PROBLEMS_SHOWN,
        max_entry_problems_shown: DEFAULT_MAX_ENTRY_PROBLEMS_SHOWN,
    }
}

fn lcov(report: &str) -> Config {
    config(Some(CoverageFormat::Lcov), Some(report))
}

mod build_coverage {
    use super::*;

    fn build(root: &str, files: &[ReportFile]) -> Coverage {
        match build_coverage(root, files) {
            Ok(coverage) => coverage,
            Err(err) => panic!("building the coverage failed: {err:?}"),
        }
    }

    fn assert_source_not_found(root: &str, files: &[ReportFile], expected_path: &str) {
        match build_coverage(root, files) {
            Err(ReportError::SourceNotFound { path }) => assert_eq!(path, expected_path),
            other => panic!("expected {expected_path:?} not to be found, got {other:?}"),
        }
    }

    #[test]
    fn no_files() {
        let tmp = TestDir::new();
        let coverage = build(&tmp.path(""), &[]);
        assert!(coverage.is_empty());
        assert_eq!(coverage.files(), Vec::<&str>::new());
    }

    #[test]
    fn relative_path_is_recorded_under_its_resolved_path() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\nb\nc\n");
        let coverage = build(
            &tmp.path(""),
            &[file("lib/a.ex", &[(1, HIT), (3, NOT_HIT)])],
        );
        assert_eq!(coverage.files(), vec![source.as_str()]);
        assert_eq!(coverage.line_state(&source, 1), Covered);
        assert_eq!(coverage.line_state(&source, 2), NotInstrumented);
        assert_eq!(coverage.line_state(&source, 3), Uncovered);
        assert_eq!(coverage.line_state("lib/a.ex", 1), NotInstrumented);
    }

    #[test]
    fn absolute_path_inside_the_root_is_used_as_is() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\n");
        let coverage = build(&tmp.path(""), &[file(&source, &[(1, NOT_HIT)])]);
        assert_eq!(coverage.files(), vec![source.as_str()]);
        assert_eq!(coverage.line_state(&source, 1), Uncovered);
    }

    #[test]
    fn relative_path_is_relative_to_the_root() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "outer\n");
        let source = tmp.file("apps/web/lib/a.ex", "inner\n");
        let coverage = build(&tmp.path("apps/web"), &[file("lib/a.ex", &[(1, HIT)])]);
        assert_eq!(coverage.files(), vec![source.as_str()]);
    }

    #[test]
    fn every_spelling_of_a_file_is_one_file() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\nb\nc\nd\n");
        let coverage = build(
            &tmp.path(""),
            &[
                file("lib/a.ex", &[(1, NOT_HIT), (2, NOT_HIT)]),
                file("./lib/a.ex", &[(2, HIT)]),
                file("lib/../lib//a.ex", &[(3, NOT_HIT)]),
                file(&source, &[(3, NOT_HIT), (4, HIT)]),
            ],
        );
        assert_eq!(coverage.files(), vec![source.as_str()]);
        assert_eq!(
            coverage.instrumented_lines(&source),
            vec![(1, Uncovered), (2, Covered), (3, Uncovered), (4, Covered)]
        );
    }

    #[test]
    fn several_files() {
        let tmp = TestDir::new();
        let a = tmp.file("lib/a.ex", "a\n");
        let b = tmp.file("lib/deep/b.ex", "b\n");
        let c = tmp.file("c.ex", "c\n");
        let coverage = build(
            &tmp.path(""),
            &[
                file("lib/deep/b.ex", &[(1, HIT)]),
                file("c.ex", &[(1, NOT_HIT)]),
                file("lib/a.ex", &[(1, HIT)]),
            ],
        );
        assert_eq!(coverage.files(), vec![c.as_str(), a.as_str(), b.as_str()]);
        assert_eq!(coverage.line_state(&c, 1), Uncovered);
    }

    #[test]
    fn path_with_spaces_and_unicode() {
        let tmp = TestDir::new();
        let source = tmp.file("docs été/my file 日本.ex", "a\n");
        let coverage = build(
            &tmp.path(""),
            &[file("docs été/my file 日本.ex", &[(1, HIT)])],
        );
        assert_eq!(coverage.files(), vec![source.as_str()]);
    }

    #[test]
    fn existing_file_without_lines_leaves_no_trace() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        let coverage = build(&tmp.path(""), &[file("lib/a.ex", &[])]);
        assert!(coverage.is_empty());
        assert_eq!(coverage.files(), Vec::<&str>::new());
    }

    #[test]
    fn symlink_to_a_file_is_recorded_under_its_own_path() {
        let tmp = TestDir::new();
        let target = tmp.file("elsewhere/real.ex", "a\n");
        tmp.dir("proj/lib");
        let link = tmp.path("proj/lib/a.ex");
        symlink(&target, &link).expect("creating a symlink");
        let coverage = build(&tmp.path("proj"), &[file("lib/a.ex", &[(1, HIT)])]);
        assert_eq!(coverage.files(), vec![link.as_str()]);
    }

    #[test]
    fn file_that_cannot_be_read_is_still_recorded() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\n");
        let _locked = Locked::new(&source);
        let coverage = build(&tmp.path(""), &[file("lib/a.ex", &[(1, HIT)])]);
        assert_eq!(coverage.files(), vec![source.as_str()]);
    }

    #[test]
    fn files_outside_the_root_are_ignored() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        let inside = tmp.file("proj/lib/a.ex", "a\n");
        let outside = tmp.file("other/a.ex", "a\n");
        tmp.file("proj2/a.ex", "a\n");
        let coverage = build(
            &tmp.path("proj"),
            &[
                file("../other/a.ex", &[(1, NOT_HIT)]),
                file(&outside, &[(1, NOT_HIT)]),
                file("../proj2/a.ex", &[(1, NOT_HIT)]),
                file("lib/../../other/a.ex", &[(1, NOT_HIT)]),
                file("/usr/lib/elixir/lib/enum.ex", &[(1, NOT_HIT)]),
                file("lib/a.ex", &[(1, HIT)]),
            ],
        );
        assert_eq!(coverage.files(), vec![inside.as_str()]);
    }

    #[test]
    fn files_outside_the_root_are_not_looked_at() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        tmp.dir("other/dir");
        let coverage = build(
            &tmp.path("proj"),
            &[
                file("../other/missing.ex", &[(1, NOT_HIT)]),
                file("../other/dir", &[(1, NOT_HIT)]),
                file("../other/zero.ex", &[(0, NOT_HIT)]),
                file("/nowhere/at/all.ex", &[(0, HIT)]),
            ],
        );
        assert!(coverage.is_empty());
    }

    #[test]
    fn the_root_itself_is_ignored() {
        let tmp = TestDir::new();
        tmp.dir("proj/lib");
        let coverage = build(
            &tmp.path("proj"),
            &[
                file(".", &[(1, NOT_HIT)]),
                file("lib/..", &[(1, NOT_HIT)]),
                file(&tmp.path("proj"), &[(1, NOT_HIT)]),
            ],
        );
        assert!(coverage.is_empty());
    }

    #[test]
    fn path_leaving_the_root_and_coming_back_is_inside() {
        let tmp = TestDir::new();
        let source = tmp.file("proj/lib/a.ex", "a\n");
        let coverage = build(&tmp.path("proj"), &[file("../proj/lib/a.ex", &[(1, HIT)])]);
        assert_eq!(coverage.files(), vec![source.as_str()]);
    }

    #[test]
    fn file_missing_inside_the_root_is_an_error() {
        let tmp = TestDir::new();
        tmp.file("lib/b.ex", "b\n");
        assert_source_not_found(
            &tmp.path(""),
            &[file("lib/a.ex", &[(1, HIT)])],
            &tmp.path("lib/a.ex"),
        );
        assert_source_not_found(
            &tmp.path(""),
            &[file(&tmp.path("gone/a.ex"), &[(1, HIT)])],
            &tmp.path("gone/a.ex"),
        );
    }

    #[test]
    fn missing_file_without_lines_is_an_error_too() {
        let tmp = TestDir::new();
        assert_source_not_found(
            &tmp.path(""),
            &[file("lib/a.ex", &[])],
            &tmp.path("lib/a.ex"),
        );
    }

    #[test]
    fn directory_is_not_a_source_file() {
        let tmp = TestDir::new();
        tmp.dir("lib");
        assert_source_not_found(&tmp.path(""), &[file("lib", &[(1, HIT)])], &tmp.path("lib"));
    }

    #[test]
    fn path_with_a_trailing_slash_is_not_a_source_file() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        assert_source_not_found(
            &tmp.path(""),
            &[file("lib/a.ex/", &[(1, HIT)])],
            &format!("{}/", tmp.path("lib/a.ex")),
        );
        assert_source_not_found(
            &tmp.path(""),
            &[file("lib/", &[(1, HIT)])],
            &format!("{}/", tmp.path("lib")),
        );
    }

    #[test]
    fn path_going_through_a_file_is_missing() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        assert_source_not_found(
            &tmp.path(""),
            &[file("lib/a.ex/b.ex", &[(1, HIT)])],
            &tmp.path("lib/a.ex/b.ex"),
        );
    }

    #[test]
    fn broken_symlink_is_missing() {
        let tmp = TestDir::new();
        tmp.dir("lib");
        symlink(tmp.path("gone.ex"), tmp.path("lib/a.ex")).expect("creating a symlink");
        assert_source_not_found(
            &tmp.path(""),
            &[file("lib/a.ex", &[(1, HIT)])],
            &tmp.path("lib/a.ex"),
        );
    }

    #[test]
    fn first_missing_file_of_the_report_is_the_one_reported() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        assert_source_not_found(
            &tmp.path(""),
            &[
                file("lib/a.ex", &[(1, HIT)]),
                file("lib/z.ex", &[(1, HIT)]),
                file("lib/b.ex", &[(1, HIT)]),
            ],
            &tmp.path("lib/z.ex"),
        );
    }

    #[test]
    fn directory_that_cannot_be_searched_is_an_error() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\n");
        let _locked = Locked::new(&tmp.path("lib"));
        let result = build_coverage(&tmp.path(""), &[file("lib/a.ex", &[(1, HIT)])]);
        if std::fs::metadata(&source).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match result {
            Err(ReportError::SourceUnreadable { path, source: err }) => {
                assert_eq!(path, source);
                assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
            }
            other => panic!("expected a permission error, got {other:?}"),
        }
    }

    #[test]
    fn line_zero_is_an_error() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\n");
        match build_coverage(
            &tmp.path(""),
            &[file("lib/a.ex", &[(1, HIT), (0, NOT_HIT), (2, HIT)])],
        ) {
            Err(ReportError::LineZero { path }) => assert_eq!(path, source),
            other => panic!("expected a line 0 error, got {other:?}"),
        }
    }

    #[test]
    fn missing_file_is_reported_before_its_line_zero() {
        let tmp = TestDir::new();
        assert_source_not_found(
            &tmp.path(""),
            &[file("lib/a.ex", &[(0, HIT)])],
            &tmp.path("lib/a.ex"),
        );
    }

    #[test]
    fn many_files() {
        let tmp = TestDir::new();
        let files: Vec<ReportFile> = (0..500)
            .map(|n| {
                let relative = format!("lib/f{n:03}.ex");
                tmp.file(&relative, "a\nb\n");
                file(&relative, &[(1, HIT), (2, NOT_HIT)])
            })
            .collect();
        let coverage = build(&tmp.path(""), &files);
        assert_eq!(coverage.files().len(), 500);
        assert_eq!(coverage.files()[0], tmp.path("lib/f000.ex"));
        assert_eq!(coverage.line_state(&tmp.path("lib/f499.ex"), 2), Uncovered);
    }
}

mod load_coverage {
    use super::*;

    fn load(root: &str, config: &Config) -> Coverage {
        match load_coverage(root, config) {
            Ok(coverage) => coverage,
            Err(err) => panic!("loading the coverage failed: {err:?}"),
        }
    }

    fn error(root: &str, config: &Config) -> ReportError {
        match load_coverage(root, config) {
            Err(err) => err,
            Ok(coverage) => panic!("expected an error, got {coverage:?}"),
        }
    }

    #[test]
    fn report_with_relative_paths() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\nb\nc\n");
        tmp.file(
            "cover/lcov.info",
            "TN:\nSF:lib/a.ex\nDA:1,3\nDA:3,0\nLF:2\nLH:1\nend_of_record\n",
        );
        let coverage = load(&tmp.path(""), &lcov("cover/lcov.info"));
        assert_eq!(coverage.files(), vec![source.as_str()]);
        assert_eq!(
            coverage.instrumented_lines(&source),
            vec![(1, Covered), (3, Uncovered)]
        );
    }

    #[test]
    fn report_with_absolute_paths() {
        let tmp = TestDir::new();
        let a = tmp.file("lib/a.ex", "a\n");
        let b = tmp.file("lib/b.ex", "b\n");
        tmp.file(
            "cover/lcov.info",
            format!("TN:\nSF:{a}\nDA:1,0\nend_of_record\nTN:\nSF:{b}\nDA:1,7\nend_of_record\n"),
        );
        let coverage = load(&tmp.path(""), &lcov("cover/lcov.info"));
        assert_eq!(coverage.files(), vec![a.as_str(), b.as_str()]);
        assert_eq!(coverage.line_state(&a, 1), Uncovered);
        assert_eq!(coverage.line_state(&b, 1), Covered);
    }

    #[test]
    fn paths_of_the_report_are_relative_to_the_root_not_to_the_report() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\n");
        tmp.file("cover/lib/a.ex", "other\n");
        tmp.file("cover/lcov.info", "SF:lib/a.ex\nDA:1,1\nend_of_record\n");
        let coverage = load(&tmp.path(""), &lcov("cover/lcov.info"));
        assert_eq!(coverage.files(), vec![source.as_str()]);
    }

    #[test]
    fn report_path_is_relative_to_the_root() {
        let tmp = TestDir::new();
        tmp.file("lcov.info", "SF:nowhere.ex\nDA:1,1\nend_of_record\n");
        let source = tmp.file("apps/web/lib/a.ex", "a\n");
        tmp.file("apps/web/lcov.info", "SF:lib/a.ex\nDA:1,1\nend_of_record\n");
        let coverage = load(&tmp.path("apps/web"), &lcov("lcov.info"));
        assert_eq!(coverage.files(), vec![source.as_str()]);
    }

    #[test]
    fn report_path_may_be_absolute_or_outside_the_root() {
        let tmp = TestDir::new();
        let source = tmp.file("proj/lib/a.ex", "a\n");
        let report = tmp.file("build/lcov.info", "SF:lib/a.ex\nDA:1,1\nend_of_record\n");

        let coverage = load(&tmp.path("proj"), &lcov(&report));
        assert_eq!(coverage.files(), vec![source.as_str()]);

        let coverage = load(&tmp.path("proj"), &lcov("../build/lcov.info"));
        assert_eq!(coverage.files(), vec![source.as_str()]);

        let coverage = load(&tmp.path("proj"), &lcov("./lib/../../build//lcov.info"));
        assert_eq!(coverage.files(), vec![source.as_str()]);
    }

    #[test]
    fn report_path_with_spaces_and_unicode() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\n");
        tmp.file(
            "cover été/my report.info",
            "SF:lib/a.ex\nDA:1,1\nend_of_record\n",
        );
        let coverage = load(&tmp.path(""), &lcov("cover été/my report.info"));
        assert_eq!(coverage.files(), vec![source.as_str()]);
    }

    #[test]
    fn report_with_a_bom_and_crlf_line_endings() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\n");
        tmp.file(
            "lcov.info",
            b"\xEF\xBB\xBFSF:lib/a.ex\r\nDA:1,0\r\nend_of_record\r\n",
        );
        let coverage = load(&tmp.path(""), &lcov("lcov.info"));
        assert_eq!(coverage.line_state(&source, 1), Uncovered);
    }

    #[test]
    fn file_listed_in_several_sections_is_merged() {
        let tmp = TestDir::new();
        let source = tmp.file("lib/a.ex", "a\nb\n");
        tmp.file(
            "lcov.info",
            format!(
                "SF:lib/a.ex\nDA:1,0\nDA:2,0\nend_of_record\nSF:{source}\nDA:2,4\nend_of_record\n"
            ),
        );
        let coverage = load(&tmp.path(""), &lcov("lcov.info"));
        assert_eq!(
            coverage.instrumented_lines(&source),
            vec![(1, Uncovered), (2, Covered)]
        );
    }

    #[test]
    fn files_outside_the_root_are_ignored() {
        let tmp = TestDir::new();
        let source = tmp.file("proj/lib/a.ex", "a\n");
        tmp.file(
            "proj/lcov.info",
            "SF:/usr/lib/elixir/lib/enum.ex\nDA:1,0\nend_of_record\nSF:../deps/x.ex\nDA:1,0\nend_of_record\nSF:lib/a.ex\nDA:1,1\nend_of_record\n",
        );
        let coverage = load(&tmp.path("proj"), &lcov("lcov.info"));
        assert_eq!(coverage.files(), vec![source.as_str()]);
    }

    #[test]
    fn nothing_configured() {
        let tmp = TestDir::new();
        match error(&tmp.path(""), &config(None, None)) {
            ReportError::NotConfigured {
                missing_format,
                missing_report,
            } => assert_eq!((missing_format, missing_report), (true, true)),
            other => panic!("expected a configuration error, got {other:?}"),
        }
    }

    #[test]
    fn format_not_configured() {
        let tmp = TestDir::new();
        tmp.file("lcov.info", "SF:lib/a.ex\nDA:1,1\nend_of_record\n");
        match error(&tmp.path(""), &config(None, Some("lcov.info"))) {
            ReportError::NotConfigured {
                missing_format,
                missing_report,
            } => assert_eq!((missing_format, missing_report), (true, false)),
            other => panic!("expected a configuration error, got {other:?}"),
        }
    }

    #[test]
    fn report_not_configured() {
        let tmp = TestDir::new();
        for format in [CoverageFormat::Lcov, CoverageFormat::Cobertura] {
            match error(&tmp.path(""), &config(Some(format), None)) {
                ReportError::NotConfigured {
                    missing_format,
                    missing_report,
                } => assert_eq!((missing_format, missing_report), (false, true)),
                other => panic!("expected a configuration error, got {other:?}"),
            }
        }
    }

    #[test]
    fn cobertura_is_not_supported_yet() {
        let tmp = TestDir::new();
        tmp.file("coverage.xml", "<coverage/>");
        for report in ["coverage.xml", "missing.xml"] {
            match error(
                &tmp.path(""),
                &config(Some(CoverageFormat::Cobertura), Some(report)),
            ) {
                ReportError::UnsupportedFormat { format } => assert_eq!(format, "cobertura"),
                other => panic!("expected an unsupported format error, got {other:?}"),
            }
        }
    }

    #[test]
    fn report_not_found() {
        let tmp = TestDir::new();
        match error(&tmp.path(""), &lcov("cover/lcov.info")) {
            ReportError::NotFound { path } => assert_eq!(path, tmp.path("cover/lcov.info")),
            other => panic!("expected a missing report, got {other:?}"),
        }
        tmp.dir("proj");
        match error(&tmp.path("proj"), &lcov("../lcov.info")) {
            ReportError::NotFound { path } => assert_eq!(path, tmp.path("lcov.info")),
            other => panic!("expected a missing report, got {other:?}"),
        }
    }

    #[test]
    fn broken_symlink_as_report_is_not_found() {
        let tmp = TestDir::new();
        symlink(tmp.path("gone.info"), tmp.path("lcov.info")).expect("creating a symlink");
        match error(&tmp.path(""), &lcov("lcov.info")) {
            ReportError::NotFound { path } => assert_eq!(path, tmp.path("lcov.info")),
            other => panic!("expected a missing report, got {other:?}"),
        }
    }

    #[test]
    fn directory_as_report_cannot_be_read() {
        let tmp = TestDir::new();
        tmp.dir("cover");
        match error(&tmp.path(""), &lcov("cover")) {
            ReportError::Unreadable { path, .. } => assert_eq!(path, tmp.path("cover")),
            other => panic!("expected an unreadable report, got {other:?}"),
        }
    }

    #[test]
    fn report_without_read_permission_cannot_be_read() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        let report = tmp.file("lcov.info", "SF:lib/a.ex\nDA:1,1\nend_of_record\n");
        let _locked = Locked::new(&report);
        let result = load_coverage(&tmp.path(""), &lcov("lcov.info"));
        if std::fs::read(&report).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match result {
            Err(ReportError::Unreadable { path, source }) => {
                assert_eq!(path, report);
                assert_eq!(source.kind(), std::io::ErrorKind::PermissionDenied);
            }
            other => panic!("expected a permission error, got {other:?}"),
        }
    }

    #[test]
    fn invalid_report_carries_the_parser_error() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        let report = tmp.file("lcov.info", "SF:lib/a.ex\nDA:1,1\nDA:x,1\nend_of_record\n");
        match error(&tmp.path(""), &lcov("lcov.info")) {
            ReportError::Invalid { path, source } => {
                assert_eq!(path, report);
                assert_eq!(source, LcovError::InvalidLineRecord { line: 3 });
            }
            other => panic!("expected an invalid report, got {other:?}"),
        }
    }

    #[test]
    fn truncated_report_is_invalid() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        tmp.file("lcov.info", "SF:lib/a.ex\nDA:1,1\n");
        match error(&tmp.path(""), &lcov("lcov.info")) {
            ReportError::Invalid { source, .. } => {
                assert_eq!(source, LcovError::UnclosedSection { opened_at: 1 })
            }
            other => panic!("expected an invalid report, got {other:?}"),
        }
    }

    #[test]
    fn invalid_report_is_reported_before_its_missing_files() {
        let tmp = TestDir::new();
        tmp.file(
            "lcov.info",
            "SF:lib/gone.ex\nDA:1,1\nend_of_record\nDA:1,1\n",
        );
        match error(&tmp.path(""), &lcov("lcov.info")) {
            ReportError::Invalid { source, .. } => {
                assert_eq!(source, LcovError::LineRecordOutsideSection { line: 4 })
            }
            other => panic!("expected an invalid report, got {other:?}"),
        }
    }

    fn assert_empty(tmp: &TestDir, root: &str, content: &str) {
        let report = tmp.file(&format!("{root}/lcov.info"), content);
        match error(&tmp.path(root), &lcov("lcov.info")) {
            ReportError::Empty { path } => assert_eq!(path, report),
            other => panic!("expected an empty report, got {other:?}"),
        }
    }

    #[test]
    fn empty_file_is_an_empty_report() {
        let tmp = TestDir::new();
        assert_empty(&tmp, "proj", "");
        assert_empty(&tmp, "proj", "\n\n");
        assert_empty(&tmp, "proj", "TN:\n");
    }

    #[test]
    fn report_without_line_records_is_empty() {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "a\n");
        assert_empty(
            &tmp,
            "proj",
            "TN:\nSF:lib/a.ex\nLF:0\nLH:0\nend_of_record\n",
        );
    }

    #[test]
    fn report_listing_only_files_outside_the_root_is_empty() {
        let tmp = TestDir::new();
        tmp.file("other/a.ex", "a\n");
        assert_empty(
            &tmp,
            "proj",
            "SF:../other/a.ex\nDA:1,1\nend_of_record\nSF:/usr/lib/x.ex\nDA:1,0\nend_of_record\n",
        );
    }

    #[test]
    fn file_missing_inside_the_root_is_an_error() {
        let tmp = TestDir::new();
        tmp.file("lib/a.ex", "a\n");
        tmp.file(
            "lcov.info",
            "SF:lib/a.ex\nDA:1,1\nend_of_record\nSF:lib/gone.ex\nDA:1,1\nend_of_record\n",
        );
        match error(&tmp.path(""), &lcov("lcov.info")) {
            ReportError::SourceNotFound { path } => assert_eq!(path, tmp.path("lib/gone.ex")),
            other => panic!("expected a missing source file, got {other:?}"),
        }
    }

    #[test]
    fn missing_file_is_reported_rather_than_an_empty_report() {
        let tmp = TestDir::new();
        tmp.file("lcov.info", "SF:lib/gone.ex\nend_of_record\n");
        match error(&tmp.path(""), &lcov("lcov.info")) {
            ReportError::SourceNotFound { path } => assert_eq!(path, tmp.path("lib/gone.ex")),
            other => panic!("expected a missing source file, got {other:?}"),
        }
    }

    #[test]
    fn report_listing_itself_is_recorded_like_any_file() {
        let tmp = TestDir::new();
        let report = tmp.file("lcov.info", "SF:lcov.info\nDA:1,1\nend_of_record\n");
        let coverage = load(&tmp.path(""), &lcov("lcov.info"));
        assert_eq!(coverage.files(), vec![report.as_str()]);
    }
}
