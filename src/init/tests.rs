use super::*;
use crate::coverage_format::CoverageFormat;
use crate::excuse_document::{format_document, parse_document};
use crate::excuse_frontmatter::{
    Config, DEFAULT_MAX_COVERAGE_PROBLEMS_SHOWN, DEFAULT_MAX_ENTRY_PROBLEMS_SHOWN,
};
use crate::test_support::{Locked, TestDir};
use serde_json::json;
use std::fs;
use std::os::unix::fs::symlink;

fn options(cwd: &str, format: Option<&str>, report: Option<&str>) -> InitOptions {
    InitOptions {
        cwd: cwd.to_string(),
        exfile: None,
        format: format.map(str::to_string),
        report: report.map(str::to_string),
        coverage_command: None,
        all_defaults: false,
    }
}

fn with_command(cwd: &str, command: &str) -> InitOptions {
    InitOptions {
        coverage_command: Some(command.to_string()),
        ..lcov(cwd, "cover/lcov.info")
    }
}

fn lcov(cwd: &str, report: &str) -> InitOptions {
    options(cwd, Some("lcov"), Some(report))
}

fn with_file(cwd: &str, file: &str, report: &str) -> InitOptions {
    InitOptions {
        exfile: Some(file.to_string()),
        ..lcov(cwd, report)
    }
}

fn run(options: &InitOptions) -> InitResponse {
    init(options).expect("init succeeds")
}

fn error(options: &InitOptions) -> Error {
    match init(options) {
        Ok(response) => panic!("expected an error, got {response:?}"),
        Err(error) => error,
    }
}

fn read(path: &str) -> String {
    fs::read_to_string(path).expect("reading the excuse file")
}

fn response(excuse_file: &str, report: &str) -> InitResponse {
    InitResponse {
        status: Status::Ok,
        excuse_file: excuse_file.to_string(),
        format: "lcov".to_string(),
        report: report.to_string(),
        coverage_command: None,
    }
}

fn written(report: &str) -> String {
    format!("+++\nversion = 1\nformat = \"lcov\"\nreport = \"{report}\"\n+++\n")
}

fn read_config(path: &str) -> Config {
    let bytes = fs::read(path).expect("reading the excuse file");
    parse_document(&bytes)
        .expect("the written file is a valid excuse file")
        .frontmatter
        .config
}

fn lcov_config(report: &str) -> Config {
    Config {
        version: 1,
        format: Some(CoverageFormat::Lcov),
        report: Some(report.to_string()),
        coverage_command: None,
        max_coverage_problems_shown: DEFAULT_MAX_COVERAGE_PROBLEMS_SHOWN,
        max_entry_problems_shown: DEFAULT_MAX_ENTRY_PROBLEMS_SHOWN,
    }
}

fn assert_invalid_arguments(options: &InitOptions, expected: &str) {
    match error(options) {
        Error::InvalidArguments { message } => assert_eq!(message, expected, "{options:?}"),
        other => panic!("expected invalid arguments for {options:?}, got {other:?}"),
    }
}

fn assert_exists(options: &InitOptions, path: &str) {
    match error(options) {
        Error::ExcuseFileExists { path: reported } => assert_eq!(reported, path),
        other => panic!("expected an existing excuse file, got {other:?}"),
    }
}

fn assert_unwritable(options: &InitOptions, path: &str) {
    match error(options) {
        Error::ExcuseFileUnwritable { path: reported, .. } => assert_eq!(reported, path),
        other => panic!("expected an unwritable excuse file, got {other:?}"),
    }
}

mod writing {
    use super::*;

    #[test]
    fn writes_the_frontmatter_in_the_current_directory() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_eq!(
            run(&lcov(&cwd, "cover/lcov.info")),
            response("test-excuses.txt", "cover/lcov.info")
        );
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            "+++\nversion = 1\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n"
        );
    }

    #[test]
    fn all_defaults_writes_the_limits() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let options = InitOptions {
            all_defaults: true,
            ..lcov(&cwd, "cover/lcov.info")
        };
        assert_eq!(
            run(&options),
            response("test-excuses.txt", "cover/lcov.info")
        );
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            "+++\nversion = 1\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n\
             max_coverage_problems_shown = 100\nmax_entry_problems_shown = 5\n+++\n"
        );
    }

    #[test]
    fn the_file_parses_back_to_its_configuration() {
        for all_defaults in [false, true] {
            let tmp = TestDir::new();
            let cwd = tmp.dir("proj");
            let options = InitOptions {
                all_defaults,
                ..lcov(&cwd, "cover/lcov.info")
            };
            run(&options);
            let path = tmp.path("proj/test-excuses.txt");
            let bytes = fs::read(&path).expect("reading the excuse file");
            let document = parse_document(&bytes).expect("a valid excuse file");
            assert_eq!(document.frontmatter.config, lcov_config("cover/lcov.info"));
            assert!(document.frontmatter.unknown_keys.is_empty());
            assert!(document.entries.is_empty());
            assert!(document.trailing_comments.is_empty());
        }
    }

    #[test]
    fn the_file_is_already_normalized() {
        for all_defaults in [false, true] {
            let tmp = TestDir::new();
            let cwd = tmp.dir("proj");
            let options = InitOptions {
                all_defaults,
                ..lcov(&cwd, "cover/lcov.info")
            };
            run(&options);
            let content = read(&tmp.path("proj/test-excuses.txt"));
            let document = parse_document(content.as_bytes()).expect("a valid excuse file");
            assert_eq!(format_document(&document), content);
        }
    }

    #[test]
    fn the_report_does_not_have_to_exist() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        run(&lcov(&cwd, "nowhere/lcov.info"));
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            written("nowhere/lcov.info")
        );
        assert!(!fs::exists(tmp.path("proj/nowhere")).expect("looking at the path"));
    }

    #[test]
    fn excuse_files_of_the_parent_directories_are_ignored() {
        let tmp = TestDir::new();
        tmp.file("proj/test-excuses.txt", "+++\nversion = 1\n+++\n");
        let cwd = tmp.dir("proj/app");
        assert_eq!(
            run(&lcov(&cwd, "cover/lcov.info")),
            response("test-excuses.txt", "cover/lcov.info")
        );
        assert_eq!(
            read(&tmp.path("proj/app/test-excuses.txt")),
            written("cover/lcov.info")
        );
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            "+++\nversion = 1\n+++\n"
        );
    }

    #[test]
    fn nothing_else_is_created() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        run(&lcov(&cwd, "cover/lcov.info"));
        let mut names: Vec<String> = fs::read_dir(&cwd)
            .expect("listing the directory")
            .map(|entry| {
                entry
                    .expect("a directory entry")
                    .file_name()
                    .into_string()
                    .expect("a UTF-8 name")
            })
            .collect();
        names.sort();
        assert_eq!(names, vec!["test-excuses.txt"]);
    }
}

mod file_option {
    use super::*;

    #[test]
    fn relative_to_the_current_directory() {
        let tmp = TestDir::new();
        tmp.dir("proj/lib");
        let cwd = tmp.path("proj/lib");
        assert_eq!(
            run(&with_file(&cwd, "../excuses.txt", "../cover/lcov.info")),
            response("../excuses.txt", "../cover/lcov.info")
        );
        assert_eq!(
            read(&tmp.path("proj/excuses.txt")),
            written("cover/lcov.info")
        );
    }

    #[test]
    fn absolute() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        tmp.dir("other");
        let file = tmp.path("other/excuses.txt");
        assert_eq!(
            run(&with_file(&cwd, &file, "cover/lcov.info")),
            response("../other/excuses.txt", "cover/lcov.info")
        );
        assert_eq!(read(&file), written("../proj/cover/lcov.info"));
    }

    #[test]
    fn dot_segments_are_resolved() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        tmp.dir("proj/sub");
        assert_eq!(
            run(&with_file(&cwd, "./sub/../sub/./x.txt", "cover/lcov.info")),
            response("sub/x.txt", "cover/lcov.info")
        );
        assert_eq!(
            read(&tmp.path("proj/sub/x.txt")),
            written("../cover/lcov.info")
        );
    }

    #[test]
    fn name_with_spaces_and_unicode() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_eq!(
            run(&with_file(&cwd, "my excüses.txt", "cover/lcov.info")),
            response("my excüses.txt", "cover/lcov.info")
        );
        assert_eq!(
            read(&tmp.path("proj/my excüses.txt")),
            written("cover/lcov.info")
        );
    }
}

mod report_path {
    use super::*;

    fn written_report(cwd: &str, file: Option<&str>, report: &str) -> (String, String) {
        let options = InitOptions {
            exfile: file.map(str::to_string),
            ..lcov(cwd, report)
        };
        let response = run(&options);
        let excuse_path = crate::paths::resolve(cwd, &response.excuse_file);
        let config = read_config(&excuse_path);
        (
            config.report.expect("a report path"),
            response.report.clone(),
        )
    }

    #[test]
    fn relative_to_the_current_directory_written_relative_to_the_excuse_file() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj/lib");
        assert_eq!(
            written_report(&cwd, Some("../test-excuses.txt"), "../cover/lcov.info"),
            (
                "cover/lcov.info".to_string(),
                "../cover/lcov.info".to_string()
            )
        );
    }

    #[test]
    fn outside_the_excuse_file_directory() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_eq!(
            written_report(&cwd, None, "../cover/lcov.info"),
            (
                "../cover/lcov.info".to_string(),
                "../cover/lcov.info".to_string()
            )
        );
    }

    #[test]
    fn absolute_inside_is_written_relative() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_eq!(
            written_report(&cwd, None, &tmp.path("proj/cover/lcov.info")),
            ("cover/lcov.info".to_string(), "cover/lcov.info".to_string())
        );
    }

    #[test]
    fn absolute_elsewhere_is_written_relative() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_eq!(
            written_report(&cwd, None, &tmp.path("other/lcov.info")),
            (
                "../other/lcov.info".to_string(),
                "../other/lcov.info".to_string()
            )
        );
    }

    #[test]
    fn at_the_filesystem_root() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let depth = cwd.split('/').filter(|segment| !segment.is_empty()).count();
        let expected = format!("{}lcov.info", "../".repeat(depth));
        assert_eq!(
            written_report(&cwd, None, "/lcov.info"),
            (expected.clone(), expected)
        );
    }

    #[test]
    fn dot_segments_are_resolved() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_eq!(
            written_report(&cwd, None, "./cover/../cover/./lcov.info"),
            ("cover/lcov.info".to_string(), "cover/lcov.info".to_string())
        );
    }

    #[test]
    fn paths_that_are_not_report_files_are_written_as_given() {
        for (report, expected) in [
            (".", "."),
            ("cover/", "cover/"),
            ("test-excuses.txt", "test-excuses.txt"),
            (" ", " "),
        ] {
            let tmp = TestDir::new();
            let cwd = tmp.dir("proj");
            assert_eq!(
                written_report(&cwd, None, report),
                (expected.to_string(), expected.to_string()),
                "{report:?}"
            );
        }
    }

    #[test]
    fn spaces_and_unicode_are_written_plainly() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        run(&lcov(&cwd, "my cover/lcöv.info"));
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            written("my cover/lcöv.info")
        );
    }

    #[test]
    fn quotes_and_backslashes_are_escaped_in_a_basic_string() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let report = r#"a "b" \c"#;
        assert_eq!(run(&lcov(&cwd, report)).report, report);
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            "+++\nversion = 1\nformat = \"lcov\"\nreport = \"a \\\"b\\\" \\\\c\"\n+++\n"
        );
        assert_eq!(
            read_config(&tmp.path("proj/test-excuses.txt")),
            lcov_config(report)
        );
    }

    #[test]
    fn single_quotes_are_kept_in_a_basic_string() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        run(&lcov(&cwd, "it's/lcov.info"));
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            written("it's/lcov.info")
        );
    }

    #[test]
    fn control_characters_read_back_as_written() {
        for report in [
            "a\tb",
            "a\nb",
            "a\rb",
            "a\u{1}b",
            "a\u{1f}b",
            "a\u{7f}b",
            "x\n+++\ny",
            "a'''b\"\"\"c",
            "trailing\\",
        ] {
            let tmp = TestDir::new();
            let cwd = tmp.dir("proj");
            assert_eq!(run(&lcov(&cwd, report)).report, report, "{report:?}");
            assert_eq!(
                read_config(&tmp.path("proj/test-excuses.txt")),
                lcov_config(report),
                "{report:?}"
            );
        }
    }
}

mod coverage_command {
    use super::*;

    fn command_config(command: &str) -> Config {
        Config {
            coverage_command: Some(command.to_string()),
            ..lcov_config("cover/lcov.info")
        }
    }

    #[test]
    fn written_after_the_report() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        run(&with_command(&cwd, "mix coveralls.lcov"));
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            "+++\nversion = 1\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n\
             coverage_command = \"mix coveralls.lcov\"\n+++\n"
        );
    }

    #[test]
    fn written_before_the_limits() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let options = InitOptions {
            all_defaults: true,
            ..with_command(&cwd, "mix coveralls.lcov")
        };
        run(&options);
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            "+++\nversion = 1\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n\
             coverage_command = \"mix coveralls.lcov\"\n\
             max_coverage_problems_shown = 100\nmax_entry_problems_shown = 5\n+++\n"
        );
    }

    #[test]
    fn in_the_response() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_eq!(
            run(&with_command(&cwd, "mix coveralls.lcov")),
            InitResponse {
                coverage_command: Some("mix coveralls.lcov".to_string()),
                ..response("test-excuses.txt", "cover/lcov.info")
            }
        );
    }

    #[test]
    fn absent_from_the_file_and_the_response_without_the_option() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_eq!(run(&lcov(&cwd, "cover/lcov.info")).coverage_command, None);
        let content = read(&tmp.path("proj/test-excuses.txt"));
        assert!(!content.contains("coverage_command"), "{content}");
        assert_eq!(
            read_config(&tmp.path("proj/test-excuses.txt")).coverage_command,
            None
        );
    }

    #[test]
    fn the_file_parses_back_to_its_configuration() {
        for all_defaults in [false, true] {
            let tmp = TestDir::new();
            let cwd = tmp.dir("proj");
            let options = InitOptions {
                all_defaults,
                ..with_command(&cwd, "mix coveralls.lcov")
            };
            run(&options);
            let path = tmp.path("proj/test-excuses.txt");
            let bytes = fs::read(&path).expect("reading the excuse file");
            let document = parse_document(&bytes).expect("a valid excuse file");
            assert_eq!(
                document.frontmatter.config,
                command_config("mix coveralls.lcov")
            );
            assert!(document.frontmatter.unknown_keys.is_empty());
        }
    }

    #[test]
    fn the_file_is_already_normalized() {
        for all_defaults in [false, true] {
            let tmp = TestDir::new();
            let cwd = tmp.dir("proj");
            let options = InitOptions {
                all_defaults,
                ..with_command(&cwd, "cd .. && mix coveralls.lcov")
            };
            run(&options);
            let content = read(&tmp.path("proj/test-excuses.txt"));
            let document = parse_document(content.as_bytes()).expect("a valid excuse file");
            assert_eq!(format_document(&document), content);
        }
    }

    #[test]
    fn written_as_given() {
        for command in [
            "cd .. && mix coveralls.lcov",
            "(cd .. && mix coveralls.lcov)",
            "  npm test  ",
            " ",
            "echo $HOME ~ *.rs; true",
            "tést ✓",
            "./cover.sh",
            "../cover.sh",
            "/usr/bin/cover",
        ] {
            let tmp = TestDir::new();
            let cwd = tmp.dir("proj");
            assert_eq!(
                run(&with_command(&cwd, command))
                    .coverage_command
                    .as_deref(),
                Some(command),
                "{command:?}"
            );
            assert_eq!(
                read_config(&tmp.path("proj/test-excuses.txt")),
                command_config(command),
                "{command:?}"
            );
        }
    }

    #[test]
    fn not_resolved_as_a_path_with_the_exfile_option() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj/lib");
        let options = InitOptions {
            exfile: Some("../test-excuses.txt".to_string()),
            ..with_command(&cwd, "./cover.sh")
        };
        assert_eq!(
            run(&options).coverage_command.as_deref(),
            Some("./cover.sh")
        );
        assert_eq!(
            read_config(&tmp.path("proj/test-excuses.txt"))
                .coverage_command
                .as_deref(),
            Some("./cover.sh")
        );
    }

    #[test]
    fn quotes_and_backslashes_are_escaped_in_a_basic_string() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let command = r#"sh -c "echo 'a' \"b\"" \c"#;
        run(&with_command(&cwd, command));
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            "+++\nversion = 1\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n\
             coverage_command = \"sh -c \\\"echo 'a' \\\\\\\"b\\\\\\\"\\\" \\\\c\"\n+++\n"
        );
        assert_eq!(
            read_config(&tmp.path("proj/test-excuses.txt")),
            command_config(command)
        );
    }

    #[test]
    fn control_characters_read_back_as_written() {
        for command in [
            "a\tb",
            "mix test\nmix coveralls.lcov",
            "a\r\nb",
            "a\u{1}b",
            "a\u{1f}b",
            "a\u{7f}b",
            "x\n+++\ny",
            "a'''b\"\"\"c",
            "trailing\\",
        ] {
            let tmp = TestDir::new();
            let cwd = tmp.dir("proj");
            run(&with_command(&cwd, command));
            let content = read(&tmp.path("proj/test-excuses.txt"));
            assert_eq!(
                content.matches('\n').count(),
                6,
                "{command:?} is written on one line: {content:?}"
            );
            assert_eq!(
                read_config(&tmp.path("proj/test-excuses.txt")),
                command_config(command),
                "{command:?}"
            );
        }
    }
}

mod existing_path {
    use super::*;

    #[test]
    fn existing_file_is_left_untouched() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let path = tmp.file("proj/test-excuses.txt", "anything\n");
        assert_exists(&lcov(&cwd, "cover/lcov.info"), &path);
        assert_eq!(read(&path), "anything\n");
    }

    #[test]
    fn existing_empty_file() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let path = tmp.file("proj/test-excuses.txt", "");
        assert_exists(&lcov(&cwd, "cover/lcov.info"), &path);
        assert_eq!(read(&path), "");
    }

    #[test]
    fn existing_directory() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let path = tmp.dir("proj/test-excuses.txt");
        assert_exists(&lcov(&cwd, "cover/lcov.info"), &path);
    }

    #[test]
    fn existing_directory_with_a_trailing_slash() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        tmp.dir("proj/d");
        assert_exists(
            &with_file(&cwd, "d/", "cover/lcov.info"),
            &tmp.path("proj/d/"),
        );
    }

    #[test]
    fn symlink_to_a_file() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let target = tmp.file("proj/real.txt", "kept\n");
        let path = tmp.path("proj/test-excuses.txt");
        symlink(&target, &path).expect("creating a symlink");
        assert_exists(&lcov(&cwd, "cover/lcov.info"), &path);
        assert_eq!(read(&target), "kept\n");
    }

    #[test]
    fn symlink_to_a_directory() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let target = tmp.dir("proj/real");
        let path = tmp.path("proj/test-excuses.txt");
        symlink(&target, &path).expect("creating a symlink");
        assert_exists(&lcov(&cwd, "cover/lcov.info"), &path);
    }

    #[test]
    fn broken_symlink() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let target = tmp.path("proj/missing.txt");
        let path = tmp.path("proj/test-excuses.txt");
        symlink(&target, &path).expect("creating a symlink");
        assert_exists(&lcov(&cwd, "cover/lcov.info"), &path);
        assert!(!fs::exists(&target).expect("looking at the target"));
    }

    #[test]
    fn existing_file_given_with_the_exfile_option() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj/lib");
        let path = tmp.file("proj/excuses.txt", "kept\n");
        assert_exists(&with_file(&cwd, "../excuses.txt", "cover/lcov.info"), &path);
        assert_eq!(read(&path), "kept\n");
    }
}

mod unwritable {
    use super::*;

    #[test]
    fn missing_parent_directory_is_not_created() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_unwritable(
            &with_file(&cwd, "new/x.txt", "cover/lcov.info"),
            &tmp.path("proj/new/x.txt"),
        );
        assert!(!fs::exists(tmp.path("proj/new")).expect("looking at the path"));
    }

    #[test]
    fn trailing_slash_without_a_directory() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_unwritable(
            &with_file(&cwd, "new/", "cover/lcov.info"),
            &tmp.path("proj/new/"),
        );
        assert!(!fs::exists(tmp.path("proj/new")).expect("looking at the path"));
    }

    #[test]
    fn parent_is_a_file() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        tmp.file("proj/a.txt", "a\n");
        assert_unwritable(
            &with_file(&cwd, "a.txt/x.txt", "cover/lcov.info"),
            &tmp.path("proj/a.txt/x.txt"),
        );
        assert_eq!(read(&tmp.path("proj/a.txt")), "a\n");
    }

    #[test]
    fn read_only_directory() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let _locked = Locked::read_only(&cwd);
        assert_unwritable(
            &lcov(&cwd, "cover/lcov.info"),
            &tmp.path("proj/test-excuses.txt"),
        );
        assert!(!fs::exists(tmp.path("proj/test-excuses.txt")).expect("looking at the path"));
    }
}

mod arguments {
    use super::*;

    #[test]
    fn missing_options() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_invalid_arguments(
            &options(&cwd, None, None),
            "missing --coverage-format and --coverage-report",
        );
        assert_invalid_arguments(
            &options(&cwd, None, Some("cover/lcov.info")),
            "missing --coverage-format",
        );
        assert_invalid_arguments(
            &options(&cwd, Some("lcov"), None),
            "missing --coverage-report",
        );
    }

    #[test]
    fn missing_options_come_before_the_other_checks() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_invalid_arguments(
            &options(&cwd, Some("nope"), None),
            "missing --coverage-report",
        );
        assert_invalid_arguments(&options(&cwd, None, Some("")), "missing --coverage-format");
    }

    #[test]
    fn unknown_format() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        for (format, expected) in [
            (
                "nope",
                r#"unknown coverage format "nope", supported formats: lcov"#,
            ),
            ("", r#"unknown coverage format "", supported formats: lcov"#),
            (
                "cobertura",
                r#"unknown coverage format "cobertura", supported formats: lcov"#,
            ),
            (
                "LCOV",
                r#"unknown coverage format "LCOV", supported formats: lcov"#,
            ),
            (
                " lcov",
                r#"unknown coverage format " lcov", supported formats: lcov"#,
            ),
        ] {
            assert_invalid_arguments(
                &options(&cwd, Some(format), Some("cover/lcov.info")),
                expected,
            );
        }
    }

    #[test]
    fn unknown_format_comes_before_the_empty_report() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_invalid_arguments(
            &options(&cwd, Some("nope"), Some("")),
            r#"unknown coverage format "nope", supported formats: lcov"#,
        );
    }

    #[test]
    fn empty_report_path() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_invalid_arguments(&lcov(&cwd, ""), "--coverage-report is empty");
    }

    #[test]
    fn empty_coverage_command() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        assert_invalid_arguments(&with_command(&cwd, ""), "--coverage-command is empty");
    }

    #[test]
    fn coverage_command_holding_a_nul_character() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        for command in ["true \0", "\0", "mix test\0; mix coveralls.lcov"] {
            assert_invalid_arguments(
                &with_command(&cwd, command),
                "--coverage-command contains a NUL character",
            );
        }
        assert!(!fs::exists(tmp.path("proj/test-excuses.txt")).expect("looking at the path"));
    }

    #[test]
    fn nul_character_comes_after_the_other_checks() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let with_nul = |options: InitOptions| InitOptions {
            coverage_command: Some("true \0".to_string()),
            ..options
        };
        assert_invalid_arguments(
            &with_nul(options(&cwd, None, None)),
            "missing --coverage-format and --coverage-report",
        );
        assert_invalid_arguments(
            &with_nul(options(&cwd, Some("nope"), Some("cover/lcov.info"))),
            r#"unknown coverage format "nope", supported formats: lcov"#,
        );
        assert_invalid_arguments(&with_nul(lcov(&cwd, "")), "--coverage-report is empty");
    }

    #[test]
    fn empty_coverage_command_comes_after_the_other_checks() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let with_empty_command = |options: InitOptions| InitOptions {
            coverage_command: Some(String::new()),
            ..options
        };
        assert_invalid_arguments(
            &with_empty_command(options(&cwd, None, None)),
            "missing --coverage-format and --coverage-report",
        );
        assert_invalid_arguments(
            &with_empty_command(options(&cwd, Some("nope"), Some("cover/lcov.info"))),
            r#"unknown coverage format "nope", supported formats: lcov"#,
        );
        assert_invalid_arguments(
            &with_empty_command(lcov(&cwd, "")),
            "--coverage-report is empty",
        );
    }

    #[test]
    fn empty_coverage_command_is_checked_before_the_disk() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let existing = tmp.file("proj/test-excuses.txt", "kept\n");
        assert_invalid_arguments(&with_command(&cwd, ""), "--coverage-command is empty");
        assert_eq!(read(&existing), "kept\n");

        let missing_dir = InitOptions {
            exfile: Some("new/x.txt".to_string()),
            ..with_command(&cwd, "")
        };
        assert_invalid_arguments(&missing_dir, "--coverage-command is empty");
    }

    #[test]
    fn arguments_are_checked_before_the_disk() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let existing = tmp.file("proj/test-excuses.txt", "kept\n");
        assert_invalid_arguments(&lcov(&cwd, ""), "--coverage-report is empty");
        assert_eq!(read(&existing), "kept\n");

        let missing_dir = InitOptions {
            exfile: Some("new/x.txt".to_string()),
            ..options(&cwd, None, None)
        };
        assert_invalid_arguments(
            &missing_dir,
            "missing --coverage-format and --coverage-report",
        );
    }

    #[test]
    fn nothing_is_written_on_an_argument_error() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        error(&options(&cwd, Some("nope"), Some("cover/lcov.info")));
        error(&lcov(&cwd, ""));
        error(&options(&cwd, None, None));
        error(&with_command(&cwd, ""));
        assert!(!fs::exists(tmp.path("proj/test-excuses.txt")).expect("looking at the path"));
    }
}

mod json_encoding {
    use super::*;

    #[test]
    fn response() {
        let response = InitResponse {
            status: Status::Ok,
            excuse_file: "../test-excuses.txt".to_string(),
            format: "lcov".to_string(),
            report: "../cover/lcov.info".to_string(),
            coverage_command: Some("cd .. && mix coveralls.lcov".to_string()),
        };
        assert_eq!(
            serde_json::to_value(&response).expect("encoding"),
            json!({
                "status": "ok",
                "excuse_file": "../test-excuses.txt",
                "format": "lcov",
                "report": "../cover/lcov.info",
                "coverage_command": "cd .. && mix coveralls.lcov",
            })
        );
    }

    #[test]
    fn response_without_coverage_command() {
        let response = InitResponse {
            status: Status::Ok,
            excuse_file: "test-excuses.txt".to_string(),
            format: "lcov".to_string(),
            report: "cover/lcov.info".to_string(),
            coverage_command: None,
        };
        assert_eq!(
            serde_json::to_string(&response).expect("encoding"),
            r#"{"status":"ok","excuse_file":"test-excuses.txt","format":"lcov","report":"cover/lcov.info","coverage_command":null}"#
        );
    }
}
