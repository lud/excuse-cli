use super::*;
use crate::check::{CheckOptions, check};
use crate::check_text::render_check;
use crate::exit_codes::{CANNOT_RUN, OK, PROBLEMS_FOUND};
use crate::test_support::TestDir;
use serde_json::{Value, json};

// Hash of the lines `a` and `b`, established in the hasher tests.
const A_B: &str = "c60f8ba575c1";

const FRONTMATTER: &str =
    "+++\nversion = 1\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

// `lib/a.ex`: line 1 covered, lines 2 and 3 (`a`, `b`) uncovered, line 4 covered.
const SOURCE: &str = "x\na\nb\ny\n";
const REPORT: &str = "SF:lib/a.ex\nDA:1,1\nDA:2,0\nDA:3,0\nDA:4,1\nend_of_record\n";

struct Output {
    code: i32,
    stdout: String,
    stderr: String,
}

fn project(excuses: &str) -> TestDir {
    let tmp = TestDir::new();
    tmp.file("proj/lib/a.ex", SOURCE);
    tmp.file("proj/cover/lcov.info", REPORT);
    tmp.file("proj/test-excuses.txt", format!("{FRONTMATTER}{excuses}"));
    tmp
}

fn excused_project() -> TestDir {
    project(&format!("lib/a.ex:2-3 {A_B} a reason\n"))
}

fn excuse(cwd: &str, args: &[&str]) -> Output {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut argv = vec!["excuse"];
    argv.extend_from_slice(args);
    let code = run(argv, cwd, &mut stdout, &mut stderr);
    Output {
        code,
        stdout: String::from_utf8(stdout).expect("UTF-8 on stdout"),
        stderr: String::from_utf8(stderr).expect("UTF-8 on stderr"),
    }
}

fn core_response(cwd: &str) -> crate::check::CheckResponse {
    let options = CheckOptions {
        cwd: cwd.to_string(),
        file: None,
    };
    check(&options, &mut |_| {}).expect("the core check")
}

fn json_line(text: &str) -> Value {
    assert!(
        text.ends_with('\n') && text.matches('\n').count() == 1,
        "expected one line of JSON, got {text:?}"
    );
    serde_json::from_str(text).expect("valid JSON")
}

mod check_text_output {
    use super::*;

    #[test]
    fn check_without_problems() {
        let tmp = excused_project();
        let output = excuse(&tmp.path("proj"), &["check"]);
        assert_eq!(output.code, OK);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             report: cover/lcov.info\n\
             lines:\n\
             \x20 covered: 2\n\
             \x20 excused: 2\n\
             \x20 unexcused: 0\n\
             entry_problems: 0\n\
             coverage_problems: 0\n"
        );
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn check_with_problems() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), &["check"]);
        assert_eq!(output.code, PROBLEMS_FOUND);
        assert_eq!(
            output.stdout,
            "status: problems_found\n\
             excuse_file: test-excuses.txt\n\
             report: cover/lcov.info\n\
             lines:\n\
             \x20 covered: 2\n\
             \x20 excused: 0\n\
             \x20 unexcused: 2\n\
             entry_problems: 0\n\
             coverage_problems: 1\n\
             \x20 - kind: uncovered\n\
             \x20   range: lib/a.ex:2-3\n"
        );
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn text_is_the_default_format() {
        let tmp = project("");
        let cwd = tmp.path("proj");
        let default = excuse(&cwd, &["check"]);
        let explicit = excuse(&cwd, &["--format", "text", "check"]);
        assert_eq!(default.stdout, explicit.stdout);
        assert_eq!(default.code, explicit.code);
        assert_eq!(default.stdout, render_check(&core_response(&cwd)));
    }

    #[test]
    fn paths_are_relative_to_the_current_directory() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj/lib"), &["check"]);
        assert_eq!(output.code, PROBLEMS_FOUND);
        assert!(
            output.stdout.contains("excuse_file: ../test-excuses.txt\n"),
            "{}",
            output.stdout
        );
        assert!(
            output.stdout.contains("    range: a.ex:2-3\n"),
            "{}",
            output.stdout
        );
    }
}

mod check_json_output {
    use super::*;

    #[test]
    fn check_without_problems() {
        let tmp = excused_project();
        let output = excuse(&tmp.path("proj"), &["--format", "json", "check"]);
        assert_eq!(output.code, OK);
        assert_eq!(
            json_line(&output.stdout),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "report": "cover/lcov.info",
                "lines": {"covered": 2, "excused": 2, "unexcused": 0},
                "entry_problems": [],
                "coverage_problems": [],
            })
        );
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn check_with_problems() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), &["--format", "json", "check"]);
        assert_eq!(output.code, PROBLEMS_FOUND);
        let value = json_line(&output.stdout);
        assert_eq!(value["status"], "problems_found");
        assert_eq!(
            value["coverage_problems"],
            json!([{
                "kind": "uncovered",
                "range": "lib/a.ex:2-3",
                "path": "lib/a.ex",
                "start": 2,
                "end": 3,
            }])
        );
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn output_is_the_encoded_response_of_the_core() {
        let tmp = project("");
        let cwd = tmp.path("proj");
        let output = excuse(&cwd, &["--format", "json", "check"]);
        let expected = serde_json::to_string(&core_response(&cwd)).expect("encoding");
        assert_eq!(output.stdout, format!("{expected}\n"));
    }
}

mod global_options {
    use super::*;

    #[test]
    fn format_is_accepted_before_and_after_the_command() {
        let tmp = project("");
        let cwd = tmp.path("proj");
        let before = excuse(&cwd, &["--format", "json", "check"]);
        let after = excuse(&cwd, &["check", "--format", "json"]);
        let with_equals = excuse(&cwd, &["check", "--format=json"]);
        assert_eq!(before.stdout, after.stdout);
        assert_eq!(before.stdout, with_equals.stdout);
        assert_eq!(json_line(&before.stdout)["status"], "problems_found");
    }

    #[test]
    fn option_after_the_command_wins_over_the_same_option_before_it() {
        let tmp = excused_project();
        let cwd = tmp.path("proj");

        let output = excuse(&cwd, &["--format", "text", "check", "--format", "json"]);
        assert_eq!(output.code, OK);
        assert_eq!(json_line(&output.stdout)["status"], "ok");

        let output = excuse(&cwd, &["--format", "json", "check", "--format", "text"]);
        assert_eq!(output.code, OK);
        assert!(
            output.stdout.starts_with("status: ok\n"),
            "{}",
            output.stdout
        );

        let output = excuse(&cwd, &["-f", "nope.txt", "check", "-f", "test-excuses.txt"]);
        assert_eq!(output.code, OK, "{}", output.stderr);

        let output = excuse(&cwd, &["-f", "test-excuses.txt", "check", "-f", "nope.txt"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stderr, "error: excuse file nope.txt not found\n");
    }

    #[test]
    fn file_option_names_the_excuse_file() {
        let tmp = project("");
        tmp.file(
            "proj/lib/custom.txt",
            "+++\nversion = 1\nformat = \"lcov\"\nreport = \"../cover/lib.info\"\n+++\n",
        );
        tmp.file("proj/cover/lib.info", "SF:a.ex\nDA:1,1\nend_of_record\n");
        let cwd = tmp.path("proj");
        for args in [
            ["--file", "lib/custom.txt", "check"],
            ["-f", "lib/custom.txt", "check"],
            ["check", "--file", "lib/custom.txt"],
            ["check", "-f", "lib/custom.txt"],
            ["check", "--file=lib/custom.txt", "--format=text"],
        ] {
            let output = excuse(&cwd, &args);
            assert_eq!(output.code, OK, "args {args:?}: {}", output.stderr);
            assert!(
                output.stdout.contains("excuse_file: lib/custom.txt\n"),
                "args {args:?}: {}",
                output.stdout
            );
        }
    }

    #[test]
    fn file_option_is_relative_to_the_current_directory() {
        let tmp = excused_project();
        let output = excuse(&tmp.path(""), &["-f", "proj/test-excuses.txt", "check"]);
        assert_eq!(output.code, OK);
        assert!(
            output
                .stdout
                .contains("excuse_file: proj/test-excuses.txt\n"),
            "{}",
            output.stdout
        );
    }

    #[test]
    fn file_option_with_spaces_and_unicode() {
        let tmp = project("");
        tmp.file(
            "proj/mes excuses été.txt",
            format!("{FRONTMATTER}lib/a.ex:2-3 {A_B} a reason\n"),
        );
        let output = excuse(&tmp.path("proj"), &["-f", "mes excuses été.txt", "check"]);
        assert_eq!(output.code, OK);
        assert!(
            output.stdout.contains("excuse_file: mes excuses été.txt\n"),
            "{}",
            output.stdout
        );
    }
}

mod errors {
    use super::*;

    #[test]
    fn error_in_text_goes_to_stderr() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["check"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "error: no test-excuses.txt found in . or its parent directories\n"
        );
    }

    #[test]
    fn error_in_json_goes_to_stderr_as_one_document() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("empty");
        let output = excuse(&cwd, &["check", "--format", "json"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "excuse_file_not_found",
                "message": format!("no test-excuses.txt found in {cwd} or its parent directories"),
                "details": {"start": cwd},
            }})
        );
    }

    #[test]
    fn error_with_causes_in_text() {
        let tmp = project("lib/a.ex:2-3 nothash a reason\n");
        let output = excuse(&tmp.path("proj/lib"), &["check"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "error: invalid excuse file ../test-excuses.txt\n\
             \x20 caused by: the excuse file has 1 invalid lines\n\
             \x20 line 6: invalid hash: \"nothash\"\n"
        );
    }

    #[test]
    fn missing_file_option_target() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), &["-f", "nope.txt", "check"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(output.stderr, "error: excuse file nope.txt not found\n");

        let output = excuse(
            &tmp.path("proj"),
            &["-f", "nope.txt", "check", "--format", "json"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            json_line(&output.stderr)["error"]["code"],
            "excuse_file_missing"
        );
    }

    #[test]
    fn report_error() {
        let tmp = project("");
        std::fs::remove_file(tmp.path("proj/cover/lcov.info")).expect("removing the report");
        let output = excuse(&tmp.path("proj"), &["check"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            output.stderr,
            "error: coverage report cover/lcov.info not found\n"
        );
    }
}

mod warnings {
    use super::*;

    fn project_with_unknown_key() -> TestDir {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "x\n");
        tmp.file("proj/lcov.info", "SF:lib/a.ex\nDA:1,1\nend_of_record\n");
        tmp.file(
            "proj/test-excuses.txt",
            "+++\nversion = 1\ncolour = true\nformat = \"lcov\"\nreport = \"lcov.info\"\nshape = 1\n+++\n",
        );
        tmp
    }

    #[test]
    fn warnings_are_printed_on_stderr_in_text() {
        let tmp = project_with_unknown_key();
        let output = excuse(&tmp.path("proj"), &["check"]);
        assert_eq!(output.code, OK);
        assert!(
            output.stdout.starts_with("status: ok\n"),
            "{}",
            output.stdout
        );
        assert_eq!(
            output.stderr,
            "warning: unknown key `colour` in the frontmatter of the excuse file\n\
             warning: unknown key `shape` in the frontmatter of the excuse file\n"
        );
    }

    #[test]
    fn warnings_are_not_printed_in_json() {
        let tmp = project_with_unknown_key();
        let output = excuse(&tmp.path("proj"), &["check", "--format", "json"]);
        assert_eq!(output.code, OK);
        assert_eq!(json_line(&output.stdout)["status"], "ok");
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn warnings_come_before_the_error() {
        let tmp = TestDir::new();
        tmp.file(
            "proj/test-excuses.txt",
            "+++\nversion = 1\ncolour = true\n+++\n",
        );
        let output = excuse(&tmp.path("proj"), &["check"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "warning: unknown key `colour` in the frontmatter of the excuse file\n\
             error: the excuse file does not configure a coverage report\n"
        );
    }

    #[test]
    fn only_the_error_is_printed_in_json() {
        let tmp = TestDir::new();
        tmp.file(
            "proj/test-excuses.txt",
            "+++\nversion = 1\ncolour = true\n+++\n",
        );
        let output = excuse(&tmp.path("proj"), &["check", "--format", "json"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            json_line(&output.stderr)["error"]["code"],
            "report_not_configured"
        );
    }
}

mod argument_errors {
    use super::*;

    fn assert_usage_error(args: &[&str]) {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), args);
        assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
        assert_eq!(output.stdout, "", "args {args:?}");
        assert!(!output.stderr.is_empty(), "args {args:?}");
        assert!(
            serde_json::from_str::<Value>(&output.stderr).is_err(),
            "args {args:?}: expected text, got {}",
            output.stderr
        );
    }

    fn assert_json_usage_error(args: &[&str]) {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), args);
        assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
        assert_eq!(output.stdout, "", "args {args:?}");
        let value = json_line(&output.stderr);
        assert_eq!(value["error"]["code"], "invalid_arguments", "args {args:?}");
        assert_eq!(value["error"]["details"], json!({}), "args {args:?}");
        let message = value["error"]["message"].as_str().expect("a message");
        assert!(!message.is_empty(), "args {args:?}");
        assert_eq!(
            value["error"].as_object().expect("an object").len(),
            3,
            "args {args:?}"
        );
    }

    #[test]
    fn no_command() {
        assert_usage_error(&[]);
    }

    #[test]
    fn unknown_command() {
        assert_usage_error(&["chekc"]);
        assert_usage_error(&["CHECK"]);
    }

    #[test]
    fn unknown_option() {
        assert_usage_error(&["check", "--nope"]);
        assert_usage_error(&["--nope", "check"]);
    }

    #[test]
    fn unknown_format() {
        assert_usage_error(&["--format", "yaml", "check"]);
        assert_usage_error(&["--format", "JSON", "check"]);
        assert_usage_error(&["--format", "", "check"]);
    }

    #[test]
    fn option_without_its_value() {
        assert_usage_error(&["check", "--file"]);
        assert_usage_error(&["check", "--format"]);
    }

    #[test]
    fn option_given_twice_on_the_same_side_of_the_command() {
        assert_usage_error(&["--format", "text", "--format", "text", "check"]);
        assert_usage_error(&["check", "--format", "text", "--format", "text"]);
        assert_usage_error(&["-f", "a.txt", "-f", "b.txt", "check"]);
        assert_usage_error(&["check", "-f", "a.txt", "--file", "b.txt"]);
        assert_json_usage_error(&["check", "--format", "json", "--format", "json"]);
    }

    #[test]
    fn unexpected_argument_after_check() {
        assert_usage_error(&["check", "lib/a.ex:3"]);
    }

    #[test]
    fn argument_errors_are_json_when_json_is_asked() {
        assert_json_usage_error(&["--format", "json"]);
        assert_json_usage_error(&["--format", "json", "chekc"]);
        assert_json_usage_error(&["--format=json", "chekc"]);
        assert_json_usage_error(&["check", "--nope", "--format", "json"]);
        assert_json_usage_error(&["check", "--format", "json", "extra"]);
        assert_json_usage_error(&["check", "--format=json", "--file"]);
    }

    #[test]
    fn argument_error_message_names_the_argument() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), &["check", "--nope"]);
        assert!(output.stderr.contains("--nope"), "{}", output.stderr);

        let output = excuse(&tmp.path("proj"), &["check", "--nope", "--format", "json"]);
        let value = json_line(&output.stderr);
        let message = value["error"]["message"].as_str().expect("a message");
        assert!(message.contains("--nope"), "{message}");
    }

    #[test]
    fn argument_errors_are_found_before_the_excuse_file_is_looked_for() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["check", "--nope"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert!(output.stderr.contains("--nope"), "{}", output.stderr);
    }
}

mod help_and_version {
    use super::*;

    fn assert_help(args: &[&str]) -> String {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), args);
        assert_eq!(output.code, OK, "args {args:?}");
        assert_eq!(output.stderr, "", "args {args:?}");
        assert!(
            output.stdout.contains("Usage:"),
            "args {args:?}: {}",
            output.stdout
        );
        output.stdout
    }

    #[test]
    fn help_lists_the_commands_and_the_global_options() {
        for args in [&["--help"][..], &["-h"][..], &["help"][..]] {
            let help = assert_help(args);
            assert!(help.contains("check"), "{help}");
            assert!(help.contains("--format"), "{help}");
            assert!(help.contains("--file"), "{help}");
            assert!(help.contains("excuse"), "{help}");
        }
    }

    #[test]
    fn help_of_a_command() {
        for args in [&["check", "--help"][..], &["help", "check"][..]] {
            let help = assert_help(args);
            assert!(help.contains("excuse check"), "{help}");
            assert!(help.contains("--format"), "{help}");
        }
    }

    #[test]
    fn help_is_text_even_when_json_is_asked() {
        let help = assert_help(&["--format", "json", "--help"]);
        assert!(serde_json::from_str::<Value>(&help).is_err(), "{help}");
    }

    #[test]
    fn version() {
        let tmp = TestDir::new();
        for args in [
            &["--version"][..],
            &["-V"][..],
            &["--format", "json", "--version"][..],
        ] {
            let output = excuse(&tmp.dir("empty"), args);
            assert_eq!(output.code, OK, "args {args:?}");
            assert_eq!(
                output.stdout,
                format!("excuse {}\n", env!("CARGO_PKG_VERSION")),
                "args {args:?}"
            );
            assert_eq!(output.stderr, "", "args {args:?}");
        }
    }
}
