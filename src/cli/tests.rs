use super::*;
use crate::check::{CheckOptions, check};
use crate::check_text::render_check;
use crate::exit_codes::{CANNOT_RUN, OK, PROBLEMS_FOUND};
use crate::test_support::TestDir;
use serde_json::{Value, json};

// Hash of the lines `a` and `b`, established in the hasher tests.
const A_B: &str = "c60f8ba575c1";

const FRONTMATTER: &str =
    "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

// `lib/a.ex`: line 1 covered, lines 2 and 3 (`a`, `b`) uncovered, line 4 covered.
const SOURCE: &str = "x\na\nb\ny\n";
const REPORT: &str = "SF:lib/a.ex\nDA:1,1\nDA:2,0\nDA:3,0\nDA:4,1\nend_of_record\n";

#[derive(Debug)]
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
        exfile: None,
        run_coverage: false,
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

// The pointers to `excuse explain` that end the text of an error or of problems.
fn how_to_fix(commands: &[&str]) -> String {
    let heading = if commands.len() == 1 { "it" } else { "them" };
    let lines: String = commands
        .iter()
        .map(|command| format!("  excuse explain {command}\n"))
        .collect();
    format!("\nhow to fix {heading}:\n{lines}")
}

fn assert_ends_with_one_newline(text: &str, args: &[&str]) {
    assert!(
        text.ends_with('\n') && !text.ends_with("\n\n"),
        "args {args:?}: {text:?}"
    );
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
             \x20   range: lib/a.ex:2-3\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain check uncovered\n"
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
        assert_eq!(
            output.stderr,
            format!(
                "error: excuse file nope.txt not found\n{}",
                how_to_fix(&["excuse_file_missing"])
            )
        );
    }

    #[test]
    fn exfile_option_names_the_excuse_file() {
        let tmp = project("");
        tmp.file(
            "proj/lib/custom.txt",
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"../cover/lib.info\"\n+++\n",
        );
        tmp.file("proj/cover/lib.info", "SF:a.ex\nDA:1,1\nend_of_record\n");
        let cwd = tmp.path("proj");
        for args in [
            ["--exfile", "lib/custom.txt", "check"],
            ["-f", "lib/custom.txt", "check"],
            ["check", "--exfile", "lib/custom.txt"],
            ["check", "-f", "lib/custom.txt"],
            ["check", "--exfile=lib/custom.txt", "--format=text"],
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
    fn exfile_option_is_relative_to_the_current_directory() {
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
    fn exfile_option_with_spaces_and_unicode() {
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
            format!(
                "error: no test-excuses.txt found in . or its parent directories\n{}",
                how_to_fix(&["excuse_file_not_found"])
            )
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
             \x20 line 6: invalid hash: \"nothash\"\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain excuse_file_invalid\n"
        );
    }

    #[test]
    fn missing_exfile_option_target() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), &["-f", "nope.txt", "check"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "error: excuse file nope.txt not found\n{}",
                how_to_fix(&["excuse_file_missing"])
            )
        );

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
    fn unknown_format_lists_the_supported_formats() {
        let tmp = project("");
        tmp.file(
            "proj/test-excuses.txt",
            "+++\nversion = 2\nformat = \"cobertura\"\nreport = \"cover/lcov.info\"\n+++\n",
        );
        let output = excuse(&tmp.path("proj/lib"), &["check"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "error: invalid excuse file ../test-excuses.txt\n\
             \x20 caused by: unknown coverage format \"cobertura\" in the frontmatter, supported formats: lcov\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain excuse_file_invalid\n"
        );

        let output = excuse(&tmp.path("proj/lib"), &["check", "--format", "json"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            json_line(&output.stderr)["error"]["details"]["cause"],
            "unknown coverage format \"cobertura\" in the frontmatter, supported formats: lcov"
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
            format!(
                "error: coverage report cover/lcov.info not found\n{}",
                how_to_fix(&["report_not_found"])
            )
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
            "+++\nversion = 2\ncolour = true\nformat = \"lcov\"\nreport = \"lcov.info\"\nshape = 1\n+++\n",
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
            "+++\nversion = 2\ncolour = true\n+++\n",
        );
        let output = excuse(&tmp.path("proj"), &["check"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "warning: unknown key `colour` in the frontmatter of the excuse file\n\
             error: the excuse file does not configure a coverage report\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain report_not_configured\n"
        );
    }

    #[test]
    fn only_the_error_is_printed_in_json() {
        let tmp = TestDir::new();
        tmp.file(
            "proj/test-excuses.txt",
            "+++\nversion = 2\ncolour = true\n+++\n",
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
        assert_ends_with_one_newline(&output.stderr, args);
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
        assert_usage_error(&["check", "--exfile"]);
        assert_usage_error(&["check", "--format"]);
    }

    #[test]
    fn option_given_twice_on_the_same_side_of_the_command() {
        assert_usage_error(&["--format", "text", "--format", "text", "check"]);
        assert_usage_error(&["check", "--format", "text", "--format", "text"]);
        assert_usage_error(&["-f", "a.txt", "-f", "b.txt", "check"]);
        assert_usage_error(&["check", "-f", "a.txt", "--exfile", "b.txt"]);
        assert_json_usage_error(&["check", "--format", "json", "--format", "json"]);
    }

    #[test]
    fn file_is_not_an_alias_of_exfile() {
        assert_usage_error(&["--file", "a.txt", "check"]);
        assert_usage_error(&["check", "--file", "a.txt"]);
        assert_usage_error(&["check", "--file=a.txt"]);
        assert_usage_error(&["rm", "--file", "a.txt", "lib/a.ex:3"]);
        assert_usage_error(&["init", "--file", "a.txt", "--all-defaults"]);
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
        assert_json_usage_error(&["check", "--format=json", "--exfile"]);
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
        assert_ends_with_one_newline(&output.stdout, args);
        output.stdout
    }

    #[test]
    fn help_lists_the_commands_and_the_global_options() {
        for args in [&["--help"][..], &["-h"][..], &["help"][..]] {
            let help = assert_help(args);
            assert!(help.contains("check"), "{help}");
            assert!(help.contains("--format"), "{help}");
            assert!(help.contains("-f, --exfile"), "{help}");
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

    fn listed_commands(help: &str) -> Vec<String> {
        help.split("Commands:\n")
            .nth(1)
            .unwrap_or_else(|| panic!("no command list: {help}"))
            .lines()
            .take_while(|line| line.starts_with("  "))
            .map(|line| line.split_whitespace().next().unwrap_or("").to_string())
            .collect()
    }

    #[test]
    fn commands_are_listed_in_the_order_of_the_workflow() {
        let help = assert_help(&["--help"]);
        assert_eq!(
            listed_commands(&help),
            [
                "init", "check", "show", "add", "rm", "relocate", "move", "rehash", "explain",
                "hook", "help"
            ],
            "{help}"
        );
    }

    fn command() -> clap::Command {
        let mut command = <Cli as clap::CommandFactory>::command();
        command.build();
        command
    }

    fn subcommand<'a>(command: &'a clap::Command, name: &str) -> &'a clap::Command {
        command
            .find_subcommand(name)
            .unwrap_or_else(|| panic!("no command {name}"))
    }

    fn argument<'a>(command: &'a clap::Command, id: &str) -> &'a clap::Arg {
        command
            .get_arguments()
            .find(|argument| argument.get_id() == id)
            .unwrap_or_else(|| panic!("no argument {id} in {}", command.get_name()))
    }

    fn help_of(argument: &clap::Arg) -> Option<String> {
        argument.get_help().map(ToString::to_string)
    }

    fn value_names_of(argument: &clap::Arg) -> Option<Vec<String>> {
        argument
            .get_value_names()
            .map(|names| names.iter().map(ToString::to_string).collect())
    }

    #[test]
    fn help_of_the_program() {
        assert_eq!(
            command().get_about().map(ToString::to_string).as_deref(),
            Some(
                "Check a coverage report against the lines excused from testing, each with a reason"
            )
        );
    }

    #[test]
    fn help_of_each_command() {
        let command = command();
        for (name, about) in [
            (
                "init",
                "Create an excuse file pointing to the coverage report",
            ),
            (
                "check",
                "Check the coverage report against the excuse file and list every problem",
            ),
            (
                "add",
                "Excuse ranges of uncovered code, with one reason for all",
            ),
            (
                "show",
                "Show the entries of the excuse file with their code",
            ),
            ("rm", "Remove the entries at exactly these ranges"),
            (
                "relocate",
                "Move stale entries to where their exact code now is in the same file",
            ),
            (
                "move",
                "Move an entry to the range where its code now is, keeping its reason",
            ),
            (
                "rehash",
                "Record the hash of the current code of entries whose code changed",
            ),
            (
                "explain",
                "Explain an error or a problem, and how to fix it",
            ),
            ("hook", "Run as the hook of a coding agent"),
        ] {
            assert_eq!(
                subcommand(&command, name)
                    .get_about()
                    .map(ToString::to_string)
                    .as_deref(),
                Some(about),
                "command {name}"
            );
        }
    }

    #[test]
    fn help_of_the_claude_code_hook() {
        let command = command();
        let claude_code = subcommand(subcommand(&command, "hook"), "claude-code");
        assert_eq!(
            claude_code.get_about().map(ToString::to_string).as_deref(),
            Some("Answer a hook of Claude Code, reading its input on stdin")
        );
        let names: Vec<&str> = claude_code
            .get_subcommands()
            .map(clap::Command::get_name)
            .filter(|name| *name != "help")
            .collect();
        assert_eq!(names, ["check", "receive", "verify"]);
        assert_eq!(
            subcommand(claude_code, "verify")
                .get_about()
                .map(ToString::to_string)
                .as_deref(),
            Some("Check that the hook can work in this project, without running the check")
        );
        assert_eq!(
            subcommand(claude_code, "check")
                .get_about()
                .map(ToString::to_string)
                .as_deref(),
            Some(
                "Run the check when the agent hands over its work, and send it back with what it finds"
            )
        );
        assert_eq!(
            subcommand(claude_code, "receive")
                .get_about()
                .map(ToString::to_string)
                .as_deref(),
            Some("Give the agent the messages left for it")
        );
    }

    #[test]
    fn help_of_the_options_of_the_claude_code_check() {
        let command = command();
        let check = subcommand(
            subcommand(subcommand(&command, "hook"), "claude-code"),
            "check",
        );
        let possible = |argument: &clap::Arg| -> Vec<String> {
            argument
                .get_possible_values()
                .iter()
                .map(|value| value.get_name().to_string())
                .collect()
        };
        let defaults = |argument: &clap::Arg| -> Vec<String> {
            argument
                .get_default_values()
                .iter()
                .map(|value| value.to_string_lossy().into_owned())
                .collect()
        };

        let max_blocks = argument(check, "max_blocks");
        assert_eq!(
            help_of(max_blocks).as_deref(),
            Some("Times the agent can be sent back before it is let go: a number, or infinity")
        );
        assert_eq!(value_names_of(max_blocks), Some(vec!["N".to_string()]));
        assert_eq!(defaults(max_blocks), ["20"]);

        let on_unchanged = argument(check, "on_unchanged");
        assert_eq!(
            help_of(on_unchanged).as_deref(),
            Some("What a working tree unchanged since the last check gets")
        );
        assert_eq!(possible(on_unchanged), ["repeat", "release"]);
        assert_eq!(defaults(on_unchanged), ["repeat"]);

        let tool = argument(check, "tool");
        assert_eq!(
            help_of(tool).as_deref(),
            Some("Only check before a call of this tool, for a PreToolUse hook")
        );
        assert_eq!(value_names_of(tool), Some(vec!["NAME".to_string()]));
        assert_eq!(defaults(tool), Vec::<String>::new());

        let on_error = argument(check, "on_error");
        assert_eq!(
            help_of(on_error).as_deref(),
            Some("What an error that keeps the check from running gets")
        );
        assert_eq!(possible(on_error), ["block", "release"]);
        assert_eq!(defaults(on_error), ["block"]);
    }

    #[test]
    fn help_of_the_options_of_show() {
        let command = command();
        let show = subcommand(&command, "show");
        let defaults = |argument: &clap::Arg| -> Vec<String> {
            argument
                .get_default_values()
                .iter()
                .map(|value| value.to_string_lossy().into_owned())
                .collect()
        };
        for (id, help, value_name, default) in [
            (
                "paths",
                "Show only the entries of these files or directories",
                Some("PATH"),
                None,
            ),
            (
                "context",
                "Lines of code to show before and after each entry",
                Some("N"),
                Some("3"),
            ),
            (
                "no_line_numbers",
                "Show the code without line numbers",
                None,
                None,
            ),
            (
                "no_snippets",
                "Show the entries without their code",
                None,
                None,
            ),
            ("page", "Page of entries to show", Some("N"), Some("1")),
            (
                "per_page",
                "Number of entries per page",
                Some("N"),
                Some("5"),
            ),
            ("all", "Show every entry, without pages", None, None),
        ] {
            let argument = argument(show, id);
            assert_eq!(help_of(argument).as_deref(), Some(help), "{id}");
            if let Some(name) = value_name {
                assert_eq!(
                    value_names_of(argument),
                    Some(vec![name.to_string()]),
                    "{id}"
                );
                assert_eq!(
                    defaults(argument),
                    default
                        .map(|value| vec![value.to_string()])
                        .unwrap_or_default(),
                    "{id}"
                );
            }
        }
        assert_eq!(argument(show, "context").get_short(), Some('C'));
        assert_eq!(argument(show, "context").get_long(), Some("context"));
    }

    #[test]
    fn help_and_placeholder_of_each_argument() {
        let command = command();
        let coverage_format_help = format!(
            "Format of the coverage report (supported formats: {})",
            crate::coverage_format::CoverageFormat::names().join(", ")
        );
        let cases: [(Option<&str>, &str, &str, Option<&str>); 19] = [
            (
                None,
                "format",
                "Output format, text by default",
                Some("FORMAT"),
            ),
            (
                None,
                "exfile",
                "Excuse file to use instead of the nearest test-excuses.txt; with init, the file to create",
                Some("PATH"),
            ),
            (
                Some("init"),
                "coverage_format",
                &coverage_format_help,
                Some("NAME"),
            ),
            (
                Some("init"),
                "coverage_report",
                "Path of the coverage report, which may not exist yet",
                Some("PATH"),
            ),
            (
                Some("init"),
                "coverage_command",
                "Shell command that writes the coverage report, run by check --run-coverage",
                Some("COMMAND"),
            ),
            (
                Some("init"),
                "all_defaults",
                "Also write the display limits with their default values",
                None,
            ),
            (
                Some("check"),
                "run_coverage",
                "Run the coverage command of the excuse file before checking",
                None,
            ),
            (
                Some("add"),
                "arguments",
                "Ranges to excuse (path:line or path:start-end), then the reason",
                Some("RANGE... REASON"),
            ),
            (
                Some("add"),
                "force",
                "Accept the ranges without reading the coverage report",
                None,
            ),
            (
                Some("rm"),
                "ranges",
                "Ranges of the entries to remove",
                Some("RANGE"),
            ),
            (
                Some("rm"),
                "if_exists",
                "Skip the ranges that match no entry instead of refusing the request",
                None,
            ),
            (
                Some("relocate"),
                "git_baseline",
                "Commit to compare with when the code of an entry is found at several places, the latest one by default",
                Some("COMMIT"),
            ),
            (
                Some("move"),
                "from",
                "Range of the entry to move",
                Some("FROM"),
            ),
            (
                Some("move"),
                "to",
                "Range where its code now is",
                Some("TO"),
            ),
            (
                Some("rehash"),
                "ranges",
                "Ranges of the entries to rehash",
                Some("RANGE"),
            ),
            (
                Some("rehash"),
                "in_path",
                "Rehash every entry of this source file",
                Some("PATH"),
            ),
            (
                Some("rehash"),
                "all",
                "Rehash every entry of the excuse file",
                None,
            ),
            (
                Some("explain"),
                "name",
                "Error code, or command whose kinds of problems to list",
                Some("NAME"),
            ),
            (
                Some("explain"),
                "kind",
                "Kind of problem of that command",
                Some("KIND"),
            ),
        ];
        for (name, id, help, value_name) in cases {
            let owner = match name {
                Some(name) => subcommand(&command, name),
                None => &command,
            };
            let argument = argument(owner, id);
            assert_eq!(help_of(argument).as_deref(), Some(help), "{name:?} {id}");
            if let Some(value_name) = value_name {
                assert_eq!(
                    value_names_of(argument),
                    Some(vec![value_name.to_string()]),
                    "{name:?} {id}"
                );
            }
        }
    }

    #[test]
    fn coverage_format_help_lists_the_registered_formats() {
        let help = assert_help(&["init", "--help"]);
        let formats = crate::coverage_format::CoverageFormat::names().join(", ");
        assert!(
            help.contains(&format!("(supported formats: {formats})")),
            "{help}"
        );
    }

    fn section<'a>(help: &'a str, heading: &str) -> Option<(usize, Vec<&'a str>)> {
        let start = help.find(&format!("\n{heading}\n"))?;
        let lines = help[start..]
            .lines()
            .skip(2)
            .take_while(|line| line.starts_with("  "))
            .collect();
        Some((start, lines))
    }

    #[test]
    fn global_options_have_their_own_heading_after_the_options_of_the_command() {
        let help_args: [&[&str]; 10] = [
            &["--help"],
            &["init", "--help"],
            &["check", "--help"],
            &["add", "--help"],
            &["rm", "--help"],
            &["relocate", "--help"],
            &["move", "--help"],
            &["rehash", "--help"],
            &["hook", "--help"],
            &["hook", "claude-code", "--help"],
        ];
        for args in help_args {
            let help = assert_help(args);
            let (options_start, options) = section(&help, "Options:")
                .unwrap_or_else(|| panic!("args {args:?}: no Options section: {help}"));
            let (global_start, global) = section(&help, "Global options:")
                .unwrap_or_else(|| panic!("args {args:?}: no Global options section: {help}"));
            assert!(options_start < global_start, "args {args:?}: {help}");
            for option in ["--format", "--exfile"] {
                assert!(
                    global.iter().any(|line| line.contains(option)),
                    "args {args:?}: {option} not in Global options: {help}"
                );
                assert!(
                    !options.iter().any(|line| line.contains(option)),
                    "args {args:?}: {option} in Options: {help}"
                );
            }
        }
    }

    #[test]
    fn every_command_argument_and_option_has_a_help_text() {
        let command = command();
        let mut missing = Vec::new();
        let commands = std::iter::once(&command).chain(
            command
                .get_subcommands()
                .filter(|subcommand| subcommand.get_name() != "help"),
        );
        for owner in commands {
            let has_about = owner
                .get_about()
                .is_some_and(|about| !about.to_string().trim().is_empty());
            if !has_about {
                missing.push(owner.get_name().to_string());
            }
            for argument in owner.get_arguments() {
                let has_help = help_of(argument).is_some_and(|help| !help.trim().is_empty());
                if !has_help {
                    missing.push(format!("{} {}", owner.get_name(), argument.get_id()));
                }
            }
        }
        assert_eq!(missing, Vec::<String>::new());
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

mod add_command {
    use super::*;
    use crate::add::{AddOptions, AddResponse, add};
    use crate::add_text::render_add;
    use crate::test_support::Locked;

    // Hash of the line `a`, established in the hasher tests.
    const A: &str = "e6c632b61e96";

    fn excuses(tmp: &TestDir) -> String {
        std::fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading the excuses")
    }

    fn core_add(cwd: &str, ranges: &[&str], reason: &str) -> AddResponse {
        let options = AddOptions {
            cwd: cwd.to_string(),
            exfile: None,
            ranges: ranges.iter().map(|range| range.to_string()).collect(),
            reason: reason.to_string(),
            force: false,
        };
        add(&options, &mut |_| {}).expect("the core add")
    }

    fn assert_unchanged(tmp: &TestDir, excuses_before: &str) {
        assert_eq!(excuses(tmp), format!("{FRONTMATTER}{excuses_before}"));
    }

    #[test]
    fn add_in_text() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), &["add", "lib/a.ex:2-3", "a reason"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             added: 1\n\
             \x20 - range: lib/a.ex:2-3\n\
             \x20   reason: a reason\n"
        );
        assert_eq!(output.stderr, "");
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} a reason\n")
        );

        let output = excuse(&tmp.path("proj"), &["check"]);
        assert_eq!(output.code, OK, "{}", output.stdout);
    }

    #[test]
    fn add_in_json() {
        let tmp = project("");
        let output = excuse(
            &tmp.path("proj"),
            &["add", "lib/a.ex:2-3", "a reason", "--format", "json"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            json_line(&output.stdout),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "added": [{
                    "range": "lib/a.ex:2-3",
                    "path": "lib/a.ex",
                    "start": 2,
                    "end": 3,
                    "hash": A_B,
                    "reason": "a reason",
                }],
            })
        );
        assert_eq!(output.stderr, "");
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} a reason\n")
        );
    }

    #[test]
    fn output_is_the_rendering_of_the_core_response() {
        let args = ["lib/a.ex:3", "lib/a.ex:2"];
        let expected = core_add(&project("").path("proj"), &args, "a reason");

        let tmp = project("");
        let output = excuse(
            &tmp.path("proj"),
            &["add", "lib/a.ex:3", "lib/a.ex:2", "a reason"],
        );
        assert_eq!(output.stdout, render_add(&expected));

        let tmp = project("");
        let output = excuse(
            &tmp.path("proj"),
            &[
                "--format",
                "json",
                "add",
                "lib/a.ex:3",
                "lib/a.ex:2",
                "a reason",
            ],
        );
        let encoded = serde_json::to_string(&expected).expect("encoding");
        assert_eq!(output.stdout, format!("{encoded}\n"));
    }

    #[test]
    fn several_ranges() {
        let tmp = project("");
        let output = excuse(
            &tmp.path("proj"),
            &["add", "lib/a.ex:3", "lib/a.ex:2", "a reason"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             added: 2\n\
             \x20 - range: lib/a.ex:3\n\
             \x20   reason: a reason\n\
             \x20 - range: lib/a.ex:2\n\
             \x20   reason: a reason\n"
        );
        let written = excuses(&tmp);
        assert!(
            written.starts_with(&format!(
                "{FRONTMATTER}\nlib/a.ex\n:2         {A} a reason\n:3         "
            )),
            "{written}"
        );
        assert_eq!(excuse(&tmp.path("proj"), &["check"]).code, OK);
    }

    #[test]
    fn reason_is_cleaned() {
        let tmp = project("");
        let output = excuse(
            &tmp.path("proj"),
            &["add", "lib/a.ex:2-3", "  Debug\nhelper\r\n "],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert!(
            output.stdout.ends_with("    reason: Debug helper\n"),
            "{}",
            output.stdout
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} Debug helper\n")
        );
    }

    #[test]
    fn from_a_subdirectory() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj/lib"), &["add", "a.ex:2-3", "a reason"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: ../test-excuses.txt\n\
             added: 1\n\
             \x20 - range: a.ex:2-3\n\
             \x20   reason: a reason\n"
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} a reason\n")
        );
    }

    #[test]
    fn exfile_option_names_the_excuse_file_to_write() {
        let tmp = project("");
        tmp.file("proj/custom.txt", FRONTMATTER);
        let output = excuse(
            &tmp.path("proj"),
            &["add", "-f", "custom.txt", "lib/a.ex:2-3", "a reason"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert!(
            output.stdout.contains("excuse_file: custom.txt\n"),
            "{}",
            output.stdout
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path("proj/custom.txt")).expect("reading custom.txt"),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} a reason\n")
        );
        assert_unchanged(&tmp, "");
    }

    #[test]
    fn options_before_between_and_after_the_arguments() {
        for args in [
            &["add", "--force", "lib/a.ex:2-3", "a reason"][..],
            &["add", "lib/a.ex:2-3", "--force", "a reason"][..],
            &["add", "lib/a.ex:2-3", "a reason", "--force"][..],
            &["add", "lib/a.ex:2-3", "--format", "text", "a reason"][..],
            &[
                "add",
                "lib/a.ex:2-3",
                "a reason",
                "--exfile",
                "test-excuses.txt",
            ][..],
            &[
                "--format",
                "text",
                "add",
                "lib/a.ex:2-3",
                "a reason",
                "--force",
            ][..],
        ] {
            let tmp = project("");
            let output = excuse(&tmp.path("proj"), args);
            assert_eq!(output.code, OK, "args {args:?}: {}", output.stderr);
            assert!(
                output
                    .stdout
                    .ends_with("  - range: lib/a.ex:2-3\n    reason: a reason\n"),
                "args {args:?}: {}",
                output.stdout
            );
            assert_eq!(
                excuses(&tmp),
                format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} a reason\n"),
                "args {args:?}"
            );
        }

        for args in [
            &["add", "lib/a.ex:2-3", "--format=json", "a reason"][..],
            &[
                "add",
                "lib/a.ex:2-3",
                "a reason",
                "--format",
                "json",
                "--force",
            ][..],
        ] {
            let tmp = project("");
            let output = excuse(&tmp.path("proj"), args);
            assert_eq!(output.code, OK, "args {args:?}: {}", output.stderr);
            assert_eq!(
                json_line(&output.stdout)["added"][0]["reason"],
                "a reason",
                "args {args:?}"
            );
        }
    }

    #[test]
    fn force_skips_the_report() {
        let tmp = project("");
        std::fs::remove_file(tmp.path("proj/cover/lcov.info")).expect("removing the report");
        let output = excuse(&tmp.path("proj"), &["add", "lib/a.ex:2-3", "a reason"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "error: coverage report cover/lcov.info not found\n{}",
                how_to_fix(&["report_not_found"])
            )
        );
        assert_unchanged(&tmp, "");

        let output = excuse(
            &tmp.path("proj"),
            &["add", "--force", "lib/a.ex:2-3", "a reason"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} a reason\n")
        );
    }

    #[test]
    fn force_accepts_a_covered_line() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), &["add", "lib/a.ex:1", "a reason"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_unchanged(&tmp, "");

        let output = excuse(
            &tmp.path("proj"),
            &["add", "lib/a.ex:1", "a reason", "--force"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        let written = excuses(&tmp);
        assert!(
            written.starts_with(&format!("{FRONTMATTER}\nlib/a.ex\n:1         ")),
            "{written}"
        );
    }

    #[test]
    fn arguments_starting_with_a_dash_come_after_a_separator() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), &["add", "lib/a.ex:2-3", "-x legacy"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert!(output.stderr.contains("-x"), "{}", output.stderr);
        assert_unchanged(&tmp, "");

        for (args, reason) in [
            (&["add", "--", "lib/a.ex:2-3", "-x legacy"][..], "-x legacy"),
            (&["add", "lib/a.ex:2-3", "--", "-- legacy"][..], "-- legacy"),
            (&["add", "--force", "--", "lib/a.ex:2-3", "-"][..], "-"),
        ] {
            let tmp = project("");
            let output = excuse(&tmp.path("proj"), args);
            assert_eq!(output.code, OK, "args {args:?}: {}", output.stderr);
            assert_eq!(
                excuses(&tmp),
                format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} {reason}\n"),
                "args {args:?}"
            );
        }
    }

    #[test]
    fn checks_of_the_core_on_the_arguments() {
        let tmp = project("");
        for (args, message) in [
            (
                &["add", "lib/a.ex:2"][..],
                "the reason is missing: the last argument `lib/a.ex:2` is a range",
            ),
            (&["add", "a reason"][..], "at least one range is required"),
            (
                &["add", "--force", "a reason"][..],
                "at least one range is required",
            ),
            (
                &["add", "lib/a.ex:2", "Debug", "helper"][..],
                "invalid range `Debug`: expected `path:line` or `path:start-end`",
            ),
            (
                &["add", "lib/a.ex:0", "a reason"][..],
                "invalid range `lib/a.ex:0`: invalid line number",
            ),
            (&["add", "lib/a.ex:2", " \n "][..], "the reason is empty"),
        ] {
            let output = excuse(&tmp.path("proj"), args);
            assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
            assert_eq!(output.stdout, "", "args {args:?}");
            assert_eq!(
                output.stderr,
                format!("error: {message}\n{}", how_to_fix(&["invalid_arguments"])),
                "args {args:?}"
            );

            let mut json_args = args.to_vec();
            json_args.extend_from_slice(&["--format", "json"]);
            let output = excuse(&tmp.path("proj"), &json_args);
            assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
            assert_eq!(output.stdout, "", "args {args:?}");
            assert_eq!(
                json_line(&output.stderr),
                json!({"error": {
                    "code": "invalid_arguments",
                    "message": message,
                    "details": {},
                }}),
                "args {args:?}"
            );
        }
        assert_unchanged(&tmp, "");
    }

    #[test]
    fn checks_of_the_core_on_the_arguments_come_before_the_excuse_file_is_looked_for() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["add", "lib/a.ex:2"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            output.stderr,
            format!(
                "error: the reason is missing: the last argument `lib/a.ex:2` is a range\n{}",
                how_to_fix(&["invalid_arguments"])
            )
        );
    }

    #[test]
    fn refusal_in_text() {
        let tmp = excused_project();
        let output = excuse(
            &tmp.path("proj"),
            &["add", "lib/a.ex:3", "lib/a.ex:1", "a reason"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "error: cannot add to the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/a.ex:3: overlaps the entry lib/a.ex:2-3 at line 6\n\
             \x20 lib/a.ex:1: covered lines: 1\n\
             \n\
             how to fix them:\n\
             \x20 excuse explain add overlap\n\
             \x20 excuse explain add covered\n"
        );
        assert_unchanged(&tmp, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
    }

    #[test]
    fn refusal_from_a_subdirectory() {
        let tmp = excused_project();
        let output = excuse(
            &tmp.path("proj/lib"),
            &[
                "add",
                "a.ex:3",
                "../lib/a.ex:1",
                "../other/a.ex:1",
                "a reason",
            ],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "error: cannot add to the excuse file ../test-excuses.txt: the request has 3 problems\n\
             \x20 a.ex:3: overlaps the entry a.ex:2-3 at line 6\n\
             \x20 a.ex:1: covered lines: 1\n\
             \x20 ../other/a.ex:1: no such file\n\
             \n\
             how to fix them:\n\
             \x20 excuse explain add overlap\n\
             \x20 excuse explain add covered\n\
             \x20 excuse explain add missing_file\n"
        );
    }

    #[test]
    fn refusal_in_json() {
        let tmp = excused_project();
        let root = tmp.path("proj");
        let output = excuse(
            &root,
            &[
                "add",
                "lib/a.ex:3",
                "lib/a.ex:1",
                "a reason",
                "--format",
                "json",
            ],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "add_refused",
                "message": format!(
                    "cannot add to the excuse file {root}/test-excuses.txt: the request has 2 problems"
                ),
                "details": {
                    "path": format!("{root}/test-excuses.txt"),
                    "problems": [
                        {
                            "kind": "overlap",
                            "range": format!("{root}/lib/a.ex:3"),
                            "path": format!("{root}/lib/a.ex"),
                            "start": 3,
                            "end": 3,
                            "other": {"line": 6, "range": format!("{root}/lib/a.ex:2-3")},
                        },
                        {
                            "kind": "covered",
                            "range": format!("{root}/lib/a.ex:1"),
                            "path": format!("{root}/lib/a.ex"),
                            "start": 1,
                            "end": 1,
                            "covered": [1],
                        },
                    ],
                },
            }})
        );
    }

    #[test]
    fn unwritable_excuse_file() {
        let tmp = project("");
        let _locked = Locked::read_only(&tmp.path("proj/test-excuses.txt"));
        let output = excuse(&tmp.path("proj"), &["add", "lib/a.ex:2-3", "a reason"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "error: cannot write the excuse file test-excuses.txt\n  caused by: permission denied\n{}",
                how_to_fix(&["excuse_file_unwritable"])
            )
        );

        let output = excuse(
            &tmp.path("proj"),
            &["add", "lib/a.ex:2-3", "a reason", "--format", "json"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        let value = json_line(&output.stderr);
        assert_eq!(value["error"]["code"], "excuse_file_unwritable");
        assert_eq!(
            value["error"]["details"]["path"],
            tmp.path("proj/test-excuses.txt")
        );
        assert_unchanged(&tmp, "");
    }

    #[test]
    fn warnings_come_before_the_response_in_text_only() {
        let frontmatter = "+++\nversion = 2\ncolour = true\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";
        for json in [false, true] {
            let tmp = project("");
            tmp.file("proj/test-excuses.txt", frontmatter);
            let mut args = vec!["add", "lib/a.ex:2-3", "a reason"];
            if json {
                args.extend_from_slice(&["--format", "json"]);
            }
            let output = excuse(&tmp.path("proj"), &args);
            assert_eq!(output.code, OK, "{}", output.stderr);
            if json {
                assert_eq!(output.stderr, "");
                assert_eq!(json_line(&output.stdout)["status"], "ok");
            } else {
                assert_eq!(
                    output.stderr,
                    "warning: unknown key `colour` in the frontmatter of the excuse file\n"
                );
                assert!(
                    output.stdout.starts_with("status: ok\n"),
                    "{}",
                    output.stdout
                );
            }
        }
    }
}

mod add_argument_errors {
    use super::*;

    fn assert_usage_error(args: &[&str]) {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), args);
        assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
        assert_eq!(output.stdout, "", "args {args:?}");
        assert!(!output.stderr.is_empty(), "args {args:?}");
        assert!(
            !output.stderr.contains("test-excuses.txt"),
            "args {args:?}: {}",
            output.stderr
        );
        assert!(
            serde_json::from_str::<Value>(&output.stderr).is_err(),
            "args {args:?}: expected text, got {}",
            output.stderr
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading"),
            FRONTMATTER,
            "args {args:?}"
        );
    }

    fn assert_json_usage_error(args: &[&str]) {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), args);
        assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
        assert_eq!(output.stdout, "", "args {args:?}");
        let value = json_line(&output.stderr);
        assert_eq!(value["error"]["code"], "invalid_arguments", "args {args:?}");
        assert_eq!(value["error"]["details"], json!({}), "args {args:?}");
    }

    #[test]
    fn no_argument() {
        assert_usage_error(&["add"]);
        assert_usage_error(&["add", "--force"]);
        assert_usage_error(&["add", "--"]);
        assert_json_usage_error(&["add", "--format", "json"]);
        assert_json_usage_error(&["--format=json", "add", "--force"]);
    }

    #[test]
    fn no_argument_is_found_before_the_excuse_file_is_looked_for() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["add"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert!(
            !output.stderr.contains("test-excuses.txt"),
            "{}",
            output.stderr
        );
    }

    #[test]
    fn force_given_twice() {
        assert_usage_error(&["add", "--force", "lib/a.ex:2-3", "--force", "a reason"]);
        assert_usage_error(&["add", "--force", "--force", "lib/a.ex:2-3", "a reason"]);
    }

    #[test]
    fn force_is_an_option_of_add_only() {
        assert_usage_error(&["--force", "add", "lib/a.ex:2-3", "a reason"]);
        assert_usage_error(&["check", "--force"]);
    }

    #[test]
    fn unknown_option() {
        assert_usage_error(&["add", "--nope", "lib/a.ex:2-3", "a reason"]);
        assert_usage_error(&["add", "lib/a.ex:2-3", "a reason", "-n"]);
        assert_json_usage_error(&[
            "add",
            "lib/a.ex:2-3",
            "a reason",
            "--nope",
            "--format",
            "json",
        ]);
    }

    #[test]
    fn help_of_add() {
        for args in [
            &["add", "--help"][..],
            &["help", "add"][..],
            &["add", "-h"][..],
        ] {
            let tmp = TestDir::new();
            let output = excuse(&tmp.dir("empty"), args);
            assert_eq!(output.code, OK, "args {args:?}");
            assert_eq!(output.stderr, "", "args {args:?}");
            let help = output.stdout;
            assert!(help.contains("Usage:"), "{help}");
            assert!(help.contains("excuse add"), "{help}");
            assert!(help.contains("--force"), "{help}");
            assert!(help.contains("--format"), "{help}");
        }

        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["--help"]);
        assert!(output.stdout.contains("add"), "{}", output.stdout);
    }
}

mod rm_command {
    use super::*;
    use crate::rm::{RmOptions, RmResponse, rm};
    use crate::rm_text::render_rm;
    use crate::test_support::Locked;

    const H: &str = "111111111111";

    fn excuses(tmp: &TestDir) -> String {
        std::fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading the excuses")
    }

    fn core_rm(cwd: &str, ranges: &[&str], if_exists: bool) -> RmResponse {
        let options = RmOptions {
            cwd: cwd.to_string(),
            exfile: None,
            ranges: ranges.iter().map(|range| range.to_string()).collect(),
            if_exists,
        };
        rm(&options, &mut |_| {}).expect("the core rm")
    }

    fn commented_project() -> TestDir {
        project(&format!(
            "# Legacy parser helpers\nlib/a.ex:2-3 {A_B} Debug helper\nlib/b.ex:4 {H} Unreachable\n"
        ))
    }

    #[test]
    fn rm_in_text() {
        let tmp = commented_project();
        let output = excuse(&tmp.path("proj"), &["rm", "lib/a.ex:2-3"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             removed: 1\n\
             \x20 - entry: lib/a.ex:2-3\n\
             \x20   line: 7\n\
             \x20   reason: Debug helper\n\
             \x20   comments: moved above lib/b.ex:4, to review\n\
             \x20     # Legacy parser helpers\n\
             skipped: 0\n"
        );
        assert_eq!(output.stderr, "");
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/b.ex\n# Legacy parser helpers\n:4         {H} Unreachable\n"
            )
        );
    }

    #[test]
    fn rm_in_json() {
        let tmp = commented_project();
        let output = excuse(
            &tmp.path("proj"),
            &["rm", "lib/a.ex:2-3", "--format", "json"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            json_line(&output.stdout),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "removed": [{
                    "line": 7,
                    "range": "lib/a.ex:2-3",
                    "path": "lib/a.ex",
                    "start": 2,
                    "end": 3,
                    "hash": A_B,
                    "reason": "Debug helper",
                    "comments": ["# Legacy parser helpers"],
                    "comments_moved_to": {"kind": "entry", "range": "lib/b.ex:4",
                                          "path": "lib/b.ex", "start": 4, "end": 4},
                }],
                "skipped": [],
            })
        );
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn output_is_the_rendering_of_the_core_response() {
        let args = ["lib/b.ex:4", "lib/a.ex:2-3", "lib/z.ex:1"];
        let expected = core_rm(&commented_project().path("proj"), &args, true);

        let tmp = commented_project();
        let output = excuse(
            &tmp.path("proj"),
            &[
                "rm",
                "--if-exists",
                "lib/b.ex:4",
                "lib/a.ex:2-3",
                "lib/z.ex:1",
            ],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stdout, render_rm(&expected));

        let tmp = commented_project();
        let output = excuse(
            &tmp.path("proj"),
            &[
                "--format",
                "json",
                "rm",
                "lib/b.ex:4",
                "lib/a.ex:2-3",
                "lib/z.ex:1",
                "--if-exists",
            ],
        );
        let encoded = serde_json::to_string(&expected).expect("encoding");
        assert_eq!(output.stdout, format!("{encoded}\n"));
    }

    #[test]
    fn from_a_subdirectory() {
        let tmp = excused_project();
        let output = excuse(&tmp.path("proj/lib"), &["rm", "a.ex:2-3"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: ../test-excuses.txt\n\
             removed: 1\n\
             \x20 - entry: a.ex:2-3\n\
             \x20   line: 6\n\
             \x20   reason: a reason\n\
             skipped: 0\n"
        );
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn if_exists_skips_ranges_not_found() {
        let tmp = excused_project();
        let output = excuse(
            &tmp.path("proj"),
            &["rm", "lib/a.ex:9", "--if-exists", "lib/a.ex:3"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             removed: 0\n\
             skipped: 2\n\
             \x20 - kind: not_found\n\
             \x20   range: lib/a.ex:9\n\
             \x20 - kind: overlap\n\
             \x20   range: lib/a.ex:3\n\
             \x20   entries: lib/a.ex:2-3 at line 6\n"
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:2-3 {A_B} a reason\n")
        );
    }

    #[test]
    fn refusal_in_text() {
        let tmp = excused_project();
        let output = excuse(
            &tmp.path("proj"),
            &["rm", "lib/a.ex:9", "lib/a.ex:3", "lib/a.ex:2-3"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "error: cannot remove from the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/a.ex:9: no entry at this range\n\
             \x20 lib/a.ex:3: no entry at this range, overlaps the entry lib/a.ex:2-3 at line 6\n\
             \n\
             how to fix them:\n\
             \x20 excuse explain rm not_found\n\
             \x20 excuse explain rm overlap\n"
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:2-3 {A_B} a reason\n")
        );
    }

    #[test]
    fn refusal_from_a_subdirectory() {
        let tmp = excused_project();
        let output = excuse(&tmp.path("proj/lib"), &["rm", "a.ex:3", "../other.ex:1"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            output.stderr,
            "error: cannot remove from the excuse file ../test-excuses.txt: the request has 2 problems\n\
             \x20 a.ex:3: no entry at this range, overlaps the entry a.ex:2-3 at line 6\n\
             \x20 ../other.ex:1: no entry at this range\n\
             \n\
             how to fix them:\n\
             \x20 excuse explain rm overlap\n\
             \x20 excuse explain rm not_found\n"
        );
    }

    #[test]
    fn refusal_in_json() {
        let tmp = excused_project();
        let root = tmp.path("proj");
        let output = excuse(&root, &["rm", "lib/a.ex:3", "--format=json"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "rm_refused",
                "message": format!(
                    "cannot remove from the excuse file {root}/test-excuses.txt: the request has 1 problem"
                ),
                "details": {
                    "path": format!("{root}/test-excuses.txt"),
                    "problems": [{
                        "kind": "overlap",
                        "range": format!("{root}/lib/a.ex:3"),
                        "path": format!("{root}/lib/a.ex"),
                        "start": 3,
                        "end": 3,
                        "entries": [{"line": 6, "range": format!("{root}/lib/a.ex:2-3")}],
                    }],
                },
            }})
        );
    }

    #[test]
    fn no_coverage_report_is_needed() {
        let tmp = excused_project();
        std::fs::remove_file(tmp.path("proj/cover/lcov.info")).expect("removing the report");
        let output = excuse(&tmp.path("proj"), &["rm", "lib/a.ex:2-3"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn exfile_option_names_the_excuse_file_to_write() {
        let tmp = excused_project();
        tmp.file(
            "proj/custom.txt",
            format!("{FRONTMATTER}lib/a.ex:2-3 {A_B} custom\n"),
        );
        let output = excuse(
            &tmp.path("proj"),
            &["rm", "lib/a.ex:2-3", "-f", "custom.txt"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert!(
            output.stdout.contains("excuse_file: custom.txt\n"),
            "{}",
            output.stdout
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path("proj/custom.txt")).expect("reading custom.txt"),
            FRONTMATTER
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:2-3 {A_B} a reason\n")
        );
    }

    #[test]
    fn invalid_range() {
        let tmp = excused_project();
        let output = excuse(&tmp.path("proj"), &["rm", "lib/a.ex:2-3", "lib/a.ex:0"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "error: invalid range `lib/a.ex:0`: invalid line number\n{}",
                how_to_fix(&["invalid_arguments"])
            )
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:2-3 {A_B} a reason\n")
        );
    }

    #[test]
    fn range_starting_with_a_dash_comes_after_a_separator() {
        let tmp = project(&format!("-x.ex:1 {H} dash\n"));
        let output = excuse(&tmp.path("proj"), &["rm", "-x.ex:1"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert!(output.stderr.contains("-x"), "{}", output.stderr);

        let output = excuse(&tmp.path("proj"), &["rm", "--", "-x.ex:1"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(excuses(&tmp), FRONTMATTER);
    }

    #[test]
    fn unwritable_excuse_file() {
        let tmp = excused_project();
        let _locked = Locked::read_only(&tmp.path("proj/test-excuses.txt"));
        let output = excuse(&tmp.path("proj"), &["rm", "lib/a.ex:2-3"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "error: cannot write the excuse file test-excuses.txt\n  caused by: permission denied\n{}",
                how_to_fix(&["excuse_file_unwritable"])
            )
        );
    }

    #[test]
    fn warnings_come_before_the_response_in_text_only() {
        let frontmatter = "+++\nversion = 2\ncolour = true\n+++\n";
        for json in [false, true] {
            let tmp = project("");
            tmp.file(
                "proj/test-excuses.txt",
                format!("{frontmatter}lib/a.ex:2-3 {A_B} r\n"),
            );
            let mut args = vec!["rm", "lib/a.ex:2-3"];
            if json {
                args.push("--format=json");
            }
            let output = excuse(&tmp.path("proj"), &args);
            assert_eq!(output.code, OK, "{}", output.stderr);
            if json {
                assert_eq!(output.stderr, "");
                assert_eq!(json_line(&output.stdout)["status"], "ok");
            } else {
                assert_eq!(
                    output.stderr,
                    "warning: unknown key `colour` in the frontmatter of the excuse file\n"
                );
                assert!(
                    output.stdout.starts_with("status: ok\n"),
                    "{}",
                    output.stdout
                );
            }
        }
    }
}

mod rm_argument_errors {
    use super::*;

    fn assert_usage_error(args: &[&str]) {
        let tmp = excused_project();
        let output = excuse(&tmp.path("proj"), args);
        assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
        assert_eq!(output.stdout, "", "args {args:?}");
        assert!(!output.stderr.is_empty(), "args {args:?}");
        assert!(
            serde_json::from_str::<Value>(&output.stderr).is_err(),
            "args {args:?}: expected text, got {}",
            output.stderr
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading"),
            format!("{FRONTMATTER}lib/a.ex:2-3 {A_B} a reason\n"),
            "args {args:?}"
        );
    }

    fn assert_json_usage_error(args: &[&str]) {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), args);
        assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
        assert_eq!(output.stdout, "", "args {args:?}");
        let value = json_line(&output.stderr);
        assert_eq!(value["error"]["code"], "invalid_arguments", "args {args:?}");
        assert_eq!(value["error"]["details"], json!({}), "args {args:?}");
    }

    #[test]
    fn no_range() {
        assert_usage_error(&["rm"]);
        assert_usage_error(&["rm", "--if-exists"]);
        assert_usage_error(&["rm", "--"]);
        assert_json_usage_error(&["rm", "--format", "json"]);
        assert_json_usage_error(&["--format=json", "rm", "--if-exists"]);
    }

    #[test]
    fn no_range_is_found_before_the_excuse_file_is_looked_for() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["rm"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert!(
            !output.stderr.contains("test-excuses.txt"),
            "{}",
            output.stderr
        );
    }

    #[test]
    fn if_exists_given_twice() {
        assert_usage_error(&["rm", "--if-exists", "lib/a.ex:2-3", "--if-exists"]);
    }

    #[test]
    fn options_of_other_commands() {
        assert_usage_error(&["rm", "--force", "lib/a.ex:2-3"]);
        assert_usage_error(&["add", "--if-exists", "lib/a.ex:2-3", "a reason"]);
        assert_usage_error(&["check", "--if-exists"]);
        assert_usage_error(&["--if-exists", "rm", "lib/a.ex:2-3"]);
    }

    #[test]
    fn unknown_option() {
        assert_usage_error(&["rm", "--nope", "lib/a.ex:2-3"]);
        assert_json_usage_error(&["rm", "lib/a.ex:2-3", "--nope", "--format", "json"]);
    }

    #[test]
    fn help_of_rm() {
        for args in [
            &["rm", "--help"][..],
            &["help", "rm"][..],
            &["rm", "-h"][..],
        ] {
            let tmp = TestDir::new();
            let output = excuse(&tmp.dir("empty"), args);
            assert_eq!(output.code, OK, "args {args:?}");
            assert_eq!(output.stderr, "", "args {args:?}");
            let help = output.stdout;
            assert!(help.contains("Usage:"), "{help}");
            assert!(help.contains("excuse rm"), "{help}");
            assert!(help.contains("--if-exists"), "{help}");
            assert!(help.contains("--format"), "{help}");
        }

        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["--help"]);
        assert!(output.stdout.contains("rm"), "{}", output.stdout);
    }
}

mod rehash_command {
    use super::*;
    use crate::rehash::{RehashOptions, RehashResponse, RehashTarget, rehash};
    use crate::rehash_text::render_rehash;
    use crate::test_support::Locked;

    const OLD: &str = "000000000000";

    fn excuses(tmp: &TestDir) -> String {
        std::fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading the excuses")
    }

    fn core_rehash(cwd: &str, target: RehashTarget) -> RehashResponse {
        let options = RehashOptions {
            cwd: cwd.to_string(),
            exfile: None,
            target,
        };
        rehash(&options, &mut |_| {}).expect("the core rehash")
    }

    fn stale_project() -> TestDir {
        let tmp = project(&format!(
            "lib/a.ex:2-3 {OLD} Debug helper\nlib/x.ex:1 {OLD} other file\n"
        ));
        tmp.file("proj/lib/x.ex", "x\n");
        tmp
    }

    #[test]
    fn rehash_in_text() {
        let tmp = stale_project();
        let output = excuse(&tmp.path("proj"), &["rehash", "lib/a.ex:2-3"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             rehashed: 1\n\
             \x20 - entry: lib/a.ex:2-3\n\
             \x20   line: 6\n\
             \x20   reason: Debug helper\n\
             unchanged: 0\n"
        );
        assert_eq!(output.stderr, "");
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} Debug helper\n\nlib/x.ex\n:1         {OLD} other file\n"
            )
        );
    }

    #[test]
    fn rehash_in_json() {
        let tmp = stale_project();
        let output = excuse(
            &tmp.path("proj"),
            &["rehash", "lib/a.ex:2-3", "--format", "json"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            json_line(&output.stdout),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "rehashed": [{
                    "line": 6,
                    "range": "lib/a.ex:2-3",
                    "path": "lib/a.ex",
                    "start": 2,
                    "end": 3,
                    "hash": A_B,
                    "reason": "Debug helper",
                    "previous_hash": OLD,
                }],
                "unchanged": [],
            })
        );
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn every_entry() {
        let tmp = stale_project();
        let output = excuse(&tmp.path("proj"), &["rehash", "--all"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             rehashed: 2\n\
             \x20 - entry: lib/a.ex:2-3\n\
             \x20   line: 6\n\
             \x20   reason: Debug helper\n\
             \x20 - entry: lib/x.ex:1\n\
             \x20   line: 7\n\
             \x20   reason: other file\n\
             unchanged: 0\n"
        );

        let output = excuse(&tmp.path("proj"), &["--format", "json", "rehash", "--all"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            json_line(&output.stdout)["unchanged"],
            json!([{"line": 8, "range": "lib/a.ex:2-3"}, {"line": 11, "range": "lib/x.ex:1"}])
        );
    }

    #[test]
    fn one_file() {
        for args in [
            &["rehash", "--in", "lib/a.ex"][..],
            &["rehash", "--in=lib/a.ex"][..],
            &["rehash", "--in", "./lib/a.ex", "--format=json"][..],
        ] {
            let tmp = stale_project();
            let output = excuse(&tmp.path("proj"), args);
            assert_eq!(output.code, OK, "args {args:?}: {}", output.stderr);
            assert_eq!(
                excuses(&tmp),
                format!(
                    "{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} Debug helper\n\nlib/x.ex\n:1         {OLD} other file\n"
                ),
                "args {args:?}"
            );
        }
    }

    #[test]
    fn one_file_without_entries() {
        let tmp = stale_project();
        let output = excuse(&tmp.path("proj"), &["rehash", "--in", "lib/nope.ex"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\nexcuse_file: test-excuses.txt\nrehashed: 0\nunchanged: 0\n"
        );
    }

    #[test]
    fn from_a_subdirectory() {
        let tmp = stale_project();
        let output = excuse(&tmp.path("proj/lib"), &["rehash", "--in", "a.ex"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: ../test-excuses.txt\n\
             rehashed: 1\n\
             \x20 - entry: a.ex:2-3\n\
             \x20   line: 6\n\
             \x20   reason: Debug helper\n\
             unchanged: 0\n"
        );
    }

    #[test]
    fn exfile_option() {
        let tmp = stale_project();
        tmp.file("proj/config/a.ex", "a\nb\n");
        tmp.file(
            "proj/config/custom.txt",
            format!("{FRONTMATTER}a.ex:1-2 {OLD} custom\n"),
        );
        let output = excuse(
            &tmp.path("proj"),
            &["rehash", "--all", "--exfile", "config/custom.txt"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert!(
            output
                .stdout
                .starts_with("status: ok\nexcuse_file: config/custom.txt\nrehashed: 1\n"),
            "{}",
            output.stdout
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path("proj/config/custom.txt")).expect("reading"),
            format!("{FRONTMATTER}\na.ex\n:1-2       {A_B} custom\n")
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:2-3 {OLD} Debug helper\nlib/x.ex:1 {OLD} other file\n")
        );
    }

    #[test]
    fn output_is_the_rendering_of_the_core_response() {
        let targets = [
            (
                RehashTarget::Ranges(vec!["lib/x.ex:1".to_string(), "lib/a.ex:2-3".to_string()]),
                vec!["rehash", "lib/x.ex:1", "lib/a.ex:2-3"],
            ),
            (RehashTarget::All, vec!["rehash", "--all"]),
            (
                RehashTarget::In("lib/a.ex".to_string()),
                vec!["rehash", "--in", "lib/a.ex"],
            ),
        ];
        for (target, args) in targets {
            let expected = core_rehash(&stale_project().path("proj"), target);

            let tmp = stale_project();
            let output = excuse(&tmp.path("proj"), &args);
            assert_eq!(output.code, OK, "args {args:?}: {}", output.stderr);
            assert_eq!(output.stdout, render_rehash(&expected), "args {args:?}");

            let tmp = stale_project();
            let mut json_args = args.clone();
            json_args.push("--format=json");
            let output = excuse(&tmp.path("proj"), &json_args);
            let encoded = serde_json::to_string(&expected).expect("encoding");
            assert_eq!(output.stdout, format!("{encoded}\n"), "args {args:?}");
        }
    }

    #[test]
    fn refusal_in_text() {
        let tmp = stale_project();
        let output = excuse(
            &tmp.path("proj"),
            &["rehash", "lib/a.ex:9", "lib/a.ex:3", "lib/a.ex:2-3"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "error: cannot rehash entries of the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/a.ex:9: no entry at this range\n\
             \x20 lib/a.ex:3: no entry at this range, overlaps the entry lib/a.ex:2-3 at line 6\n\
             \n\
             how to fix them:\n\
             \x20 excuse explain rehash not_found\n\
             \x20 excuse explain rehash overlap\n"
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:2-3 {OLD} Debug helper\nlib/x.ex:1 {OLD} other file\n")
        );
    }

    #[test]
    fn refusal_of_entries_in_text() {
        let tmp = project(&format!(
            "lib/gone.ex:1 {OLD} gone\nlib/a.ex:4-6 {OLD} longer\n"
        ));
        let output = excuse(&tmp.path("proj/lib"), &["rehash", "--all"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "error: cannot rehash entries of the excuse file ../test-excuses.txt: the request has 2 problems\n\
             \x20 gone.ex:1 at line 6: no such file\n\
             \x20 a.ex:4-6 at line 7: past the end of the file, which has 4 lines\n\
             \n\
             how to fix them:\n\
             \x20 excuse explain rehash missing_file\n\
             \x20 excuse explain rehash past_end_of_file\n"
        );
    }

    #[test]
    fn refusal_in_json() {
        let tmp = project(&format!("lib/gone.ex:1 {OLD} gone\n"));
        let output = excuse(
            &tmp.path("proj"),
            &["rehash", "lib/b.ex:7", "lib/gone.ex:1", "--format", "json"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        let excuse_file = tmp.path("proj/test-excuses.txt");
        let b = tmp.path("proj/lib/b.ex");
        let gone = tmp.path("proj/lib/gone.ex");
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "rehash_refused",
                "message": format!(
                    "cannot rehash entries of the excuse file {excuse_file}: the request has 2 problems"
                ),
                "details": {
                    "path": excuse_file,
                    "problems": [
                        {"kind": "not_found", "range": format!("{b}:7"), "path": b,
                         "start": 7, "end": 7},
                        {"kind": "missing_file", "entry": {
                            "line": 6, "range": format!("{gone}:1"), "path": gone,
                            "start": 1, "end": 1, "hash": OLD, "reason": "gone"}},
                    ],
                },
            }})
        );
    }

    #[test]
    fn range_starting_with_a_dash_comes_after_a_separator() {
        let tmp = project(&format!("-x.ex:1 {OLD} dash\n"));
        tmp.file("proj/-x.ex", "x\n");
        let output = excuse(&tmp.path("proj"), &["rehash", "-x.ex:1"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");

        let output = excuse(&tmp.path("proj"), &["rehash", "--", "-x.ex:1"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert!(output.stdout.contains("rehashed: 1\n"), "{}", output.stdout);
    }

    #[test]
    fn unwritable_excuse_file() {
        let tmp = stale_project();
        let _locked = Locked::read_only(&tmp.path("proj/test-excuses.txt"));
        let output = excuse(&tmp.path("proj"), &["rehash", "--all"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "error: cannot write the excuse file test-excuses.txt\n  caused by: permission denied\n{}",
                how_to_fix(&["excuse_file_unwritable"])
            )
        );
    }

    #[test]
    fn unreadable_source_file() {
        let tmp = stale_project();
        let _locked = Locked::new(&tmp.path("proj/lib/x.ex"));
        let output = excuse(&tmp.path("proj"), &["rehash", "--all"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert!(
            output
                .stderr
                .starts_with("error: cannot read lib/x.ex\n  caused by: "),
            "{}",
            output.stderr
        );
        assert_eq!(output.stderr.lines().count(), 5, "{}", output.stderr);
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:2-3 {OLD} Debug helper\nlib/x.ex:1 {OLD} other file\n")
        );
    }

    #[test]
    fn warnings_come_before_the_response_in_text_only() {
        let frontmatter = "+++\nversion = 2\ncolour = true\n+++\n";
        for json in [false, true] {
            let tmp = project("");
            tmp.file(
                "proj/test-excuses.txt",
                format!("{frontmatter}lib/a.ex:2-3 {OLD} r\n"),
            );
            let mut args = vec!["rehash", "--all"];
            if json {
                args.push("--format=json");
            }
            let output = excuse(&tmp.path("proj"), &args);
            assert_eq!(output.code, OK, "{}", output.stderr);
            if json {
                assert_eq!(output.stderr, "");
                assert_eq!(json_line(&output.stdout)["status"], "ok");
            } else {
                assert_eq!(
                    output.stderr,
                    "warning: unknown key `colour` in the frontmatter of the excuse file\n"
                );
                assert!(
                    output.stdout.starts_with("status: ok\n"),
                    "{}",
                    output.stdout
                );
            }
        }
    }
}

mod rehash_argument_errors {
    use super::*;

    const OLD: &str = "000000000000";

    fn stale_body() -> String {
        format!("lib/a.ex:2-3 {OLD} a reason\n")
    }

    fn assert_usage_error(args: &[&str]) {
        let tmp = project(&stale_body());
        let output = excuse(&tmp.path("proj"), args);
        assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
        assert_eq!(output.stdout, "", "args {args:?}");
        assert!(!output.stderr.is_empty(), "args {args:?}");
        assert!(
            serde_json::from_str::<Value>(&output.stderr).is_err(),
            "args {args:?}: expected text, got {}",
            output.stderr
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading"),
            format!("{FRONTMATTER}{}", stale_body()),
            "args {args:?}"
        );
    }

    fn assert_json_usage_error(args: &[&str]) {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), args);
        assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
        assert_eq!(output.stdout, "", "args {args:?}");
        let value = json_line(&output.stderr);
        assert_eq!(value["error"]["code"], "invalid_arguments", "args {args:?}");
        assert_eq!(value["error"]["details"], json!({}), "args {args:?}");
    }

    #[test]
    fn no_target() {
        assert_usage_error(&["rehash"]);
        assert_usage_error(&["rehash", "--"]);
        assert_json_usage_error(&["rehash", "--format", "json"]);
        assert_json_usage_error(&["--format=json", "rehash"]);
    }

    #[test]
    fn no_target_is_found_before_the_excuse_file_is_looked_for() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["rehash"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert!(
            !output.stderr.contains("test-excuses.txt"),
            "{}",
            output.stderr
        );
    }

    #[test]
    fn ranges_with_another_target() {
        assert_usage_error(&["rehash", "lib/a.ex:2-3", "--all"]);
        assert_usage_error(&["rehash", "--all", "lib/a.ex:2-3"]);
        assert_usage_error(&["rehash", "--in", "lib/a.ex", "lib/a.ex:2-3"]);
        assert_usage_error(&["rehash", "lib/a.ex:2-3", "--in=lib/a.ex"]);
        assert_usage_error(&["rehash", "--all", "--", "lib/a.ex:2-3"]);
        assert_json_usage_error(&["rehash", "--all", "lib/a.ex:2-3", "--format", "json"]);
    }

    #[test]
    fn all_with_in() {
        assert_usage_error(&["rehash", "--all", "--in", "lib/a.ex"]);
        assert_usage_error(&["rehash", "--in", "lib/a.ex", "--all"]);
        assert_json_usage_error(&["rehash", "--all", "--in", "lib/a.ex", "--format=json"]);
    }

    #[test]
    fn options_given_twice() {
        assert_usage_error(&["rehash", "--all", "--all"]);
        assert_usage_error(&["rehash", "--in", "lib/a.ex", "--in", "lib/b.ex"]);
        assert_usage_error(&["rehash", "--in", "lib/a.ex", "--in", "lib/a.ex"]);
    }

    #[test]
    fn in_without_a_path() {
        assert_usage_error(&["rehash", "--in"]);
        assert_json_usage_error(&["rehash", "--format", "json", "--in"]);
    }

    #[test]
    fn options_of_other_commands() {
        assert_usage_error(&["rehash", "--force", "--all"]);
        assert_usage_error(&["rehash", "--if-exists", "lib/a.ex:2-3"]);
        assert_usage_error(&["rehash", "--reason", "new reason", "--all"]);
        assert_usage_error(&["rm", "--all"]);
        assert_usage_error(&["rm", "--in", "lib/a.ex"]);
        assert_usage_error(&["add", "--all", "a reason"]);
        assert_usage_error(&["check", "--all"]);
        assert_usage_error(&["--all", "rehash"]);
        assert_usage_error(&["--in", "lib/a.ex", "rehash"]);
    }

    #[test]
    fn unknown_option() {
        assert_usage_error(&["rehash", "--nope", "--all"]);
        assert_json_usage_error(&["rehash", "--all", "--nope", "--format", "json"]);
    }

    #[test]
    fn help_of_rehash() {
        for args in [
            &["rehash", "--help"][..],
            &["help", "rehash"][..],
            &["rehash", "-h"][..],
        ] {
            let tmp = TestDir::new();
            let output = excuse(&tmp.dir("empty"), args);
            assert_eq!(output.code, OK, "args {args:?}");
            assert_eq!(output.stderr, "", "args {args:?}");
            let help = output.stdout;
            assert!(help.contains("Usage:"), "{help}");
            assert!(help.contains("excuse rehash"), "{help}");
            assert!(help.contains("RANGE"), "{help}");
            assert!(help.contains("--all"), "{help}");
            assert!(help.contains("--in <PATH>"), "{help}");
            assert!(help.contains("--format"), "{help}");
            assert!(!help.contains("--reason"), "{help}");
            assert!(!help.contains("--force"), "{help}");
        }

        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["--help"]);
        assert!(output.stdout.contains("rehash"), "{}", output.stdout);
    }
}

mod relocate_command {
    use super::*;
    use crate::relocate::{RelocateOptions, relocate};
    use crate::relocate_text::render_relocate;
    use crate::test_support::Locked;

    const GONE: &str = "000000000000";

    fn excuses(tmp: &TestDir) -> String {
        std::fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading the excuses")
    }

    fn moved_project() -> TestDir {
        project(&format!("lib/a.ex:1-2 {A_B} Debug helper\n"))
    }

    fn unresolved_project() -> TestDir {
        let tmp = project(&format!(
            "lib/a.ex:1-2 {A_B} Debug helper\nlib/gone.ex:1 {GONE} Unreachable\n"
        ));
        tmp.file("proj/lib/gone.ex", "z\n");
        tmp
    }

    #[test]
    fn relocate_in_text() {
        let tmp = moved_project();
        let output = excuse(&tmp.path("proj"), &["relocate"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             moved: 1\n\
             \x20 - entry: lib/a.ex:2-3\n\
             \x20   line: 6\n\
             \x20   reason: Debug helper\n\
             \x20   previous_range: lib/a.ex:1-2\n\
             unresolved: 0\n"
        );
        assert_eq!(output.stderr, "");
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} Debug helper\n")
        );
    }

    #[test]
    fn relocate_in_json() {
        let tmp = moved_project();
        let output = excuse(&tmp.path("proj"), &["relocate", "--format", "json"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            json_line(&output.stdout),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "moved": [{
                    "line": 6,
                    "range": "lib/a.ex:2-3",
                    "path": "lib/a.ex",
                    "start": 2,
                    "end": 3,
                    "hash": A_B,
                    "reason": "Debug helper",
                    "previous_range": "lib/a.ex:1-2",
                }],
                "unresolved": [],
            })
        );
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn unresolved_entries_are_problems() {
        let tmp = unresolved_project();
        let output = excuse(&tmp.path("proj"), &["relocate"]);
        assert_eq!(output.code, PROBLEMS_FOUND, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: problems_found\n\
             excuse_file: test-excuses.txt\n\
             moved: 1\n\
             \x20 - entry: lib/a.ex:2-3\n\
             \x20   line: 6\n\
             \x20   reason: Debug helper\n\
             \x20   previous_range: lib/a.ex:1-2\n\
             unresolved: 1\n\
             \x20 - kind: no_match\n\
             \x20   entry: lib/gone.ex:1\n\
             \x20   line: 7\n\
             \x20   reason: Unreachable\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain relocate no_match\n"
        );
        assert_eq!(output.stderr, "");
        assert_eq!(
            excuses(&tmp),
            format!(
                "{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} Debug helper\n\nlib/gone.ex\n:1         {GONE} Unreachable\n"
            )
        );
    }

    #[test]
    fn unresolved_entries_in_json() {
        let tmp = unresolved_project();
        let output = excuse(&tmp.path("proj"), &["--format=json", "relocate"]);
        assert_eq!(output.code, PROBLEMS_FOUND, "{}", output.stderr);
        let value = json_line(&output.stdout);
        assert_eq!(value["status"], "problems_found");
        assert_eq!(
            value["unresolved"],
            json!([{"kind": "no_match", "entry": {
                "line": 7, "range": "lib/gone.ex:1", "path": "lib/gone.ex", "start": 1,
                "end": 1, "hash": GONE, "reason": "Unreachable"}}])
        );
    }

    #[test]
    fn output_is_the_rendering_of_the_core_response() {
        let expected = relocate(
            &RelocateOptions {
                cwd: unresolved_project().path("proj"),
                exfile: None,
                git_baseline: None,
            },
            &mut |_| {},
        )
        .expect("the core relocate");

        let tmp = unresolved_project();
        let output = excuse(&tmp.path("proj"), &["relocate"]);
        assert_eq!(output.stdout, render_relocate(&expected));

        let tmp = unresolved_project();
        let output = excuse(&tmp.path("proj"), &["relocate", "--format", "json"]);
        let encoded = serde_json::to_string(&expected).expect("encoding");
        assert_eq!(output.stdout, format!("{encoded}\n"));
    }

    #[test]
    fn the_limit_of_the_frontmatter_applies_to_the_text() {
        let tmp = project("");
        tmp.file(
            "proj/test-excuses.txt",
            format!(
                "+++\nversion = 2\nmax_entry_problems_shown = 1\n+++\nlib/gone.ex:1 {GONE} one\nlib/gone.ex:2 {GONE} two\n"
            ),
        );
        tmp.file("proj/lib/gone.ex", "z\nw\n");
        let output = excuse(&tmp.path("proj"), &["relocate"]);
        assert_eq!(output.code, PROBLEMS_FOUND, "{}", output.stderr);
        assert!(
            output.stdout.ends_with(
                "unresolved: 2\n  - kind: no_match\n    entry: lib/gone.ex:1\n    line: 5\n    reason: one\n  and 1 other problem\n\nhow to fix it:\n  excuse explain relocate no_match\n"
            ),
            "{}",
            output.stdout
        );

        let output = excuse(&tmp.path("proj"), &["relocate", "--format", "json"]);
        assert_eq!(
            json_line(&output.stdout)["unresolved"]
                .as_array()
                .map(Vec::len),
            Some(2)
        );
    }

    #[test]
    fn from_a_subdirectory() {
        let tmp = moved_project();
        let output = excuse(&tmp.path("proj/lib"), &["relocate"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: ../test-excuses.txt\n\
             moved: 1\n\
             \x20 - entry: a.ex:2-3\n\
             \x20   line: 6\n\
             \x20   reason: Debug helper\n\
             \x20   previous_range: a.ex:1-2\n\
             unresolved: 0\n"
        );
    }

    #[test]
    fn exfile_option() {
        let tmp = moved_project();
        tmp.file("proj/config/a.ex", "y\na\nb\n");
        tmp.file(
            "proj/config/custom.txt",
            format!("{FRONTMATTER}a.ex:1-2 {A_B} custom\n"),
        );
        let output = excuse(&tmp.path("proj"), &["relocate", "-f", "config/custom.txt"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert!(
            output
                .stdout
                .starts_with("status: ok\nexcuse_file: config/custom.txt\nmoved: 1\n"),
            "{}",
            output.stdout
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path("proj/config/custom.txt")).expect("reading"),
            format!("{FRONTMATTER}\na.ex\n:2-3       {A_B} custom\n")
        );
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}lib/a.ex:1-2 {A_B} Debug helper\n")
        );
    }

    #[test]
    fn no_coverage_report_is_needed() {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", "x\na\nb\n");
        tmp.file(
            "proj/test-excuses.txt",
            format!("+++\nversion = 2\n+++\nlib/a.ex:1-2 {A_B} r\n"),
        );
        let output = excuse(&tmp.path("proj"), &["relocate"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
    }

    #[test]
    fn unwritable_excuse_file() {
        let tmp = moved_project();
        let _locked = Locked::read_only(&tmp.path("proj/test-excuses.txt"));
        let output = excuse(&tmp.path("proj"), &["relocate"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "error: cannot write the excuse file test-excuses.txt\n  caused by: permission denied\n{}",
                how_to_fix(&["excuse_file_unwritable"])
            )
        );
    }

    #[test]
    fn warnings_come_before_the_response_in_text_only() {
        let frontmatter = "+++\nversion = 2\ncolour = true\n+++\n";
        for json in [false, true] {
            let tmp = project("");
            tmp.file(
                "proj/test-excuses.txt",
                format!("{frontmatter}lib/a.ex:1-2 {A_B} r\n"),
            );
            let mut args = vec!["relocate"];
            if json {
                args.push("--format=json");
            }
            let output = excuse(&tmp.path("proj"), &args);
            assert_eq!(output.code, OK, "{}", output.stderr);
            if json {
                assert_eq!(output.stderr, "");
                assert_eq!(json_line(&output.stdout)["status"], "ok");
            } else {
                assert_eq!(
                    output.stderr,
                    "warning: unknown key `colour` in the frontmatter of the excuse file\n"
                );
                assert!(
                    output.stdout.starts_with("status: ok\n"),
                    "{}",
                    output.stdout
                );
            }
        }
    }
}

mod relocate_git_baseline {
    use super::*;
    use crate::test_support::{committed_repo, git};

    #[test]
    fn the_entry_moves_by_the_offset_since_that_commit() {
        let tmp = TestDir::new();
        let excuses = format!("{FRONTMATTER}lib/a.ex:5-6 {A_B} Debug helper\n");
        let root = committed_repo(
            &tmp,
            "proj",
            &[
                ("test-excuses.txt", &excuses),
                ("lib/a.ex", "a\nb\nx\ny\na\nb\n"),
            ],
        );
        let baseline = git(&root, &["rev-parse", "HEAD"]);
        tmp.file("proj/lib/a.ex", "new\na\nb\nx\ny\na\nb\n");
        git(&root, &["commit", "--quiet", "--all", "-m", "source only"]);

        let output = excuse(&root, &["relocate", "--git-baseline", baseline.trim()]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             moved: 1\n\
             \x20 - entry: lib/a.ex:6-7\n\
             \x20   line: 6\n\
             \x20   reason: Debug helper\n\
             \x20   previous_range: lib/a.ex:5-6\n\
             unresolved: 0\n"
        );
    }

    #[test]
    fn an_unusable_baseline_in_text() {
        let tmp = excused_project();
        let output = excuse(
            &tmp.path("proj"),
            &["relocate", "--git-baseline", "6f13c84"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "error: cannot use the git baseline 6f13c84\n\
             \x20 caused by: not in a git repository\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain git_baseline_unusable\n"
        );
    }

    #[test]
    fn an_unusable_baseline_in_json() {
        let tmp = excused_project();
        let output = excuse(
            &tmp.path("proj"),
            &["relocate", "--git-baseline", "6f13c84", "--format", "json"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "git_baseline_unusable",
                "message": "cannot use the git baseline 6f13c84",
                "details": {"baseline": "6f13c84", "cause": "not in a git repository"},
            }})
        );
    }
}

mod move_command {
    use super::*;

    const GONE: &str = "000000000000";

    fn excuses(tmp: &TestDir) -> String {
        std::fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading the excuses")
    }

    #[test]
    fn the_same_code_in_text() {
        let tmp = project(&format!("lib/a.ex:1-2 {A_B} Debug helper\n"));
        let output = excuse(&tmp.path("proj"), &["move", "lib/a.ex:1-2", "lib/a.ex:2-3"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             moved: 1\n\
             \x20 - entry: lib/a.ex:2-3\n\
             \x20   line: 6\n\
             \x20   reason: Debug helper\n\
             \x20   previous_range: lib/a.ex:1-2\n"
        );
        assert_eq!(output.stderr, "");
        assert_eq!(
            excuses(&tmp),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} Debug helper\n")
        );
    }

    #[test]
    fn other_code_in_text() {
        let tmp = project(&format!("lib/a.ex:1-2 {GONE} Debug helper\n"));
        let output = excuse(&tmp.path("proj"), &["move", "lib/a.ex:1-2", "lib/a.ex:2-3"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "status: ok\n\
             excuse_file: test-excuses.txt\n\
             moved: 1\n\
             \x20 - entry: lib/a.ex:2-3\n\
             \x20   line: 6\n\
             \x20   reason: Debug helper\n\
             \x20   previous_range: lib/a.ex:1-2\n\
             \x20   code: changed, check that the reason still holds\n"
        );
    }

    #[test]
    fn the_response_in_json_with_its_keys_in_order() {
        let tmp = project(&format!("lib/a.ex:1-2 {GONE} Debug helper\n"));
        let output = excuse(
            &tmp.path("proj"),
            &["move", "lib/a.ex:1-2", "lib/a.ex:2-3", "--format", "json"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            format!(
                "{{\"status\":\"ok\",\"excuse_file\":\"test-excuses.txt\",\"moved\":[\
                 {{\"line\":6,\"range\":\"lib/a.ex:2-3\",\"path\":\"lib/a.ex\",\"start\":2,\"end\":3,\
                 \"hash\":\"{A_B}\",\"reason\":\"Debug helper\",\
                 \"previous_range\":\"lib/a.ex:1-2\",\"previous_hash\":\"{GONE}\"}}]}}\n"
            )
        );
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn refused_with_two_problems_in_text() {
        let tmp = excused_project();
        let output = excuse(&tmp.path("proj"), &["move", "lib/a.ex:2", "lib/a.ex:9"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            "error: cannot move an entry of the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/a.ex:2: no entry at this range, overlaps the entry lib/a.ex:2-3 at line 6\n\
             \x20 lib/a.ex:9: past the end of the file, which has 4 lines\n\
             \n\
             how to fix them:\n\
             \x20 excuse explain move not_found\n\
             \x20 excuse explain move past_end_of_file\n"
        );
    }

    #[test]
    fn refused_with_two_problems_in_json() {
        let tmp = excused_project();
        let root = tmp.path("proj");
        let output = excuse(
            &root,
            &["move", "lib/a.ex:2", "lib/a.ex:9", "--format=json"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "move_refused",
                "message": format!(
                    "cannot move an entry of the excuse file {root}/test-excuses.txt: the request has 2 problems"
                ),
                "details": {
                    "path": format!("{root}/test-excuses.txt"),
                    "problems": [
                        {"kind": "not_found", "range": format!("{root}/lib/a.ex:2"),
                         "path": format!("{root}/lib/a.ex"), "start": 2, "end": 2,
                         "entries": [{"line": 6, "range": format!("{root}/lib/a.ex:2-3")}]},
                        {"kind": "past_end_of_file", "range": format!("{root}/lib/a.ex:9"),
                         "path": format!("{root}/lib/a.ex"), "start": 9, "end": 9,
                         "file_lines": 4},
                    ],
                },
            }})
        );
    }

    #[test]
    fn refused_because_no_entry_is_at_from_nor_shares_a_line_with_it() {
        let tmp = excused_project();
        let output = excuse(&tmp.path("proj"), &["move", "lib/a.ex:4", "lib/a.ex:1"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            output.stderr,
            "error: cannot move an entry of the excuse file test-excuses.txt: the request has 1 problem\n\
             \x20 lib/a.ex:4: no entry at this range\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain move not_found\n"
        );
    }

    // The entries at lines 6 to 8 of the excuse file.
    fn refusing_project() -> TestDir {
        let tmp = project(&format!(
            "lib/a.ex:2-3 {A_B} moves\nlib/b.ex:1 {GONE} one\nlib/b.ex:2 {GONE} two\n"
        ));
        tmp.file("proj/lib/b.ex", "x\ny\nz\n");
        tmp.file("proj/lib/blank.ex", "\n");
        tmp
    }

    // A request holds at most one kind of problem for each of its two ranges: every kind
    // takes several requests.
    const REFUSED: [(&str, &str); 7] = [
        ("lib/b.ex:1-2", "lib/b.ex:3"),
        ("lib/a.ex:2-3", "../other.ex:1"),
        ("lib/a.ex:2-3", "lib:1"),
        ("lib/a.ex:2-3", "lib/nope.ex:1"),
        ("lib/a.ex:4", "lib/a.ex:9"),
        ("lib/a.ex:2-3", "lib/blank.ex:1"),
        ("lib/a.ex:2-3", "lib/b.ex:1-2"),
    ];

    #[test]
    fn a_problem_of_each_kind_in_text() {
        let expected: [&[&str]; 7] = [
            &[
                "lib/b.ex:1-2: no entry at this range, overlaps the entries lib/b.ex:1 at line 7, lib/b.ex:2 at line 8",
            ],
            &["../other.ex:1: outside the directory of the excuse file"],
            &["lib:1: not a file"],
            &["lib/nope.ex:1: no such file"],
            &[
                "lib/a.ex:4: no entry at this range",
                "lib/a.ex:9: past the end of the file, which has 4 lines",
            ],
            &["lib/blank.ex:1: only blank lines"],
            &[
                "lib/b.ex:1-2: overlaps the entry lib/b.ex:1 at line 7",
                "lib/b.ex:1-2: overlaps the entry lib/b.ex:2 at line 8",
            ],
        ];
        let tmp = refusing_project();
        for ((from, to), expected) in REFUSED.into_iter().zip(expected) {
            let output = excuse(&tmp.path("proj"), &["move", from, to]);
            assert_eq!(output.code, CANNOT_RUN, "{from} {to}");
            let problems: Vec<&str> = output
                .stderr
                .lines()
                .skip(1)
                .take_while(|line| !line.is_empty())
                .map(|line| line.strip_prefix("  ").expect("an indented problem"))
                .collect();
            assert_eq!(problems, expected, "{from} {to}");
        }
    }

    #[test]
    fn a_problem_of_each_kind_in_json() {
        let tmp = refusing_project();
        let root = tmp.path("proj");
        let a = format!("{root}/lib/a.ex");
        let b = format!("{root}/lib/b.ex");
        let other = tmp.path("other.ex");
        let lib = format!("{root}/lib");
        let nope = format!("{root}/lib/nope.ex");
        let blank = format!("{root}/lib/blank.ex");
        let expected = [
            json!([{"kind": "not_found", "range": format!("{b}:1-2"), "path": b, "start": 1,
                    "end": 2, "entries": [{"line": 7, "range": format!("{b}:1")},
                                          {"line": 8, "range": format!("{b}:2")}]}]),
            json!([{"kind": "outside_root", "range": format!("{other}:1"), "path": other,
                    "start": 1, "end": 1}]),
            json!([{"kind": "not_a_file", "range": format!("{lib}:1"), "path": lib,
                    "start": 1, "end": 1}]),
            json!([{"kind": "missing_file", "range": format!("{nope}:1"), "path": nope,
                    "start": 1, "end": 1}]),
            json!([{"kind": "not_found", "range": format!("{a}:4"), "path": a, "start": 4,
                    "end": 4, "entries": []},
                   {"kind": "past_end_of_file", "range": format!("{a}:9"), "path": a,
                    "start": 9, "end": 9, "file_lines": 4}]),
            json!([{"kind": "blank", "range": format!("{blank}:1"), "path": blank,
                    "start": 1, "end": 1}]),
            json!([{"kind": "overlap", "range": format!("{b}:1-2"), "path": b, "start": 1,
                    "end": 2, "other": {"line": 7, "range": format!("{b}:1")}},
                   {"kind": "overlap", "range": format!("{b}:1-2"), "path": b, "start": 1,
                    "end": 2, "other": {"line": 8, "range": format!("{b}:2")}}]),
        ];
        for ((from, to), expected) in REFUSED.into_iter().zip(expected) {
            let output = excuse(&root, &["move", from, to, "--format", "json"]);
            assert_eq!(output.code, CANNOT_RUN, "{from} {to}");
            assert_eq!(
                json_line(&output.stderr)["error"]["details"]["problems"],
                expected,
                "{from} {to}"
            );
        }
    }

    #[test]
    fn exfile_option_with_another_excuse_file_in_the_current_directory() {
        let body = format!("lib/a.ex:1-2 {A_B} root\n");
        let tmp = project(&body);
        let custom = tmp.file(
            "proj/custom.txt",
            format!("{FRONTMATTER}lib/a.ex:1-2 {A_B} custom\n"),
        );
        let output = excuse(
            &tmp.path("proj"),
            &["move", "lib/a.ex:1-2", "lib/a.ex:2-3", "-f", "custom.txt"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            std::fs::read_to_string(custom).expect("reading"),
            format!("{FRONTMATTER}\nlib/a.ex\n:2-3       {A_B} custom\n")
        );
        assert_eq!(excuses(&tmp), format!("{FRONTMATTER}{body}"));
    }

    #[test]
    fn a_number_of_ranges_other_than_two_is_an_argument_error() {
        let tmp = excused_project();
        for (args, named) in [
            (&["move"][..], "<FROM>"),
            (&["move", "lib/a.ex:2-3"][..], "<TO>"),
            (
                &["move", "lib/a.ex:2-3", "lib/a.ex:1", "lib/a.ex:4"][..],
                "'lib/a.ex:4'",
            ),
        ] {
            let output = excuse(&tmp.path("proj"), args);
            assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
            assert_eq!(output.stdout, "", "args {args:?}");
            assert!(
                output.stderr.contains(named),
                "args {args:?}: {}",
                output.stderr
            );
        }
    }
}

mod relocate_argument_errors {
    use super::*;

    fn assert_usage_error(args: &[&str]) {
        let body = format!("lib/a.ex:1-2 {A_B} a reason\n");
        let tmp = project(&body);
        let output = excuse(&tmp.path("proj"), args);
        assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
        assert_eq!(output.stdout, "", "args {args:?}");
        assert!(!output.stderr.is_empty(), "args {args:?}");
        assert!(
            serde_json::from_str::<Value>(&output.stderr).is_err(),
            "args {args:?}: expected text, got {}",
            output.stderr
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading"),
            format!("{FRONTMATTER}{body}"),
            "args {args:?}"
        );
    }

    #[test]
    fn no_argument_is_accepted() {
        assert_usage_error(&["relocate", "lib/a.ex:1-2"]);
        assert_usage_error(&["relocate", "--", "lib/a.ex:1-2"]);
        assert_usage_error(&["relocate", "lib/a.ex"]);
    }

    #[test]
    fn options_of_other_commands() {
        assert_usage_error(&["relocate", "--no-check"]);
        assert_usage_error(&["relocate", "--all"]);
        assert_usage_error(&["relocate", "--in", "lib/a.ex"]);
        assert_usage_error(&["relocate", "--force"]);
        assert_usage_error(&["relocate", "--if-exists"]);
    }

    #[test]
    fn unknown_option_in_json() {
        let tmp = TestDir::new();
        let output = excuse(
            &tmp.dir("empty"),
            &["relocate", "--nope", "--format", "json"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        let value = json_line(&output.stderr);
        assert_eq!(value["error"]["code"], "invalid_arguments");
        assert_eq!(value["error"]["details"], json!({}));
    }

    #[test]
    fn help_of_relocate() {
        for args in [
            &["relocate", "--help"][..],
            &["help", "relocate"][..],
            &["relocate", "-h"][..],
        ] {
            let tmp = TestDir::new();
            let output = excuse(&tmp.dir("empty"), args);
            assert_eq!(output.code, OK, "args {args:?}");
            assert_eq!(output.stderr, "", "args {args:?}");
            let help = output.stdout;
            assert!(help.contains("Usage:"), "{help}");
            assert!(help.contains("excuse relocate"), "{help}");
            assert!(help.contains("--format"), "{help}");
            assert!(!help.contains("--no-check"), "{help}");
        }

        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["--help"]);
        assert!(output.stdout.contains("relocate"), "{}", output.stdout);
    }
}

mod init_command {
    use super::*;
    use crate::init::{InitOptions, init};
    use crate::init_text::render_init;

    const WRITTEN: &str =
        "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

    fn read(path: &str) -> String {
        std::fs::read_to_string(path).expect("reading the excuse file")
    }

    fn exists(path: &str) -> bool {
        std::fs::exists(path).expect("looking at the path")
    }

    #[test]
    fn text_output_is_the_rendered_response() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let output = excuse(
            &cwd,
            &[
                "init",
                "--coverage-format",
                "lcov",
                "--coverage-report",
                "cover/lcov.info",
            ],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert_eq!(
            output.stdout,
            "status: ok\nexcuse_file: test-excuses.txt\nformat: lcov\nreport: cover/lcov.info\n"
        );
        assert_eq!(read(&tmp.path("proj/test-excuses.txt")), WRITTEN);
    }

    #[test]
    fn text_output_matches_the_core() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj/lib");
        let output = excuse(
            &cwd,
            &[
                "init",
                "--coverage-format=lcov",
                "--coverage-report=../cover/lcov.info",
                "--coverage-command=mix coveralls.lcov",
                "--exfile",
                "../test-excuses.txt",
            ],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        std::fs::remove_file(tmp.path("proj/test-excuses.txt")).expect("removing the file");
        let response = init(&InitOptions {
            cwd: cwd.clone(),
            exfile: Some("../test-excuses.txt".to_string()),
            format: Some("lcov".to_string()),
            report: Some("../cover/lcov.info".to_string()),
            coverage_command: Some("mix coveralls.lcov".to_string()),
            all_defaults: false,
        })
        .expect("the core init");
        assert_eq!(output.stdout, render_init(&response));
    }

    #[test]
    fn json_output() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let output = excuse(
            &cwd,
            &[
                "--format",
                "json",
                "init",
                "--coverage-format",
                "lcov",
                "--coverage-report",
                "cover/lcov.info",
            ],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert_eq!(
            json_line(&output.stdout),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "format": "lcov",
                "report": "cover/lcov.info",
                "coverage_command": null,
            })
        );
    }

    #[test]
    fn coverage_command() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let output = excuse(
            &cwd,
            &[
                "init",
                "--coverage-format",
                "lcov",
                "--coverage-report",
                "cover/lcov.info",
                "--coverage-command",
                "cd .. && mix coveralls.lcov",
            ],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert_eq!(
            output.stdout,
            "status: ok\nexcuse_file: test-excuses.txt\nformat: lcov\nreport: cover/lcov.info\n\
             coverage_command: cd .. && mix coveralls.lcov\n"
        );
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n\
             coverage_command = \"cd .. && mix coveralls.lcov\"\n+++\n"
        );
    }

    #[test]
    fn coverage_command_in_json() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let output = excuse(
            &cwd,
            &[
                "init",
                "--format=json",
                "--coverage-format=lcov",
                "--coverage-report=cover/lcov.info",
                "--coverage-command=mix coveralls.lcov",
            ],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            json_line(&output.stdout),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "format": "lcov",
                "report": "cover/lcov.info",
                "coverage_command": "mix coveralls.lcov",
            })
        );
    }

    #[test]
    fn coverage_command_starting_with_a_dash() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let output = excuse(
            &cwd,
            &[
                "init",
                "--coverage-format",
                "lcov",
                "--coverage-report",
                "cover/lcov.info",
                "--coverage-command=-x",
            ],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n\
             coverage_command = \"-x\"\n+++\n"
        );
    }

    #[test]
    fn all_defaults() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let output = excuse(
            &cwd,
            &[
                "init",
                "--all-defaults",
                "--coverage-format",
                "lcov",
                "--coverage-report",
                "cover/lcov.info",
            ],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n\
             max_coverage_problems_shown = 100\nmax_entry_problems_shown = 5\n+++\n"
        );
    }

    #[test]
    fn exfile_option_before_or_after_the_command() {
        for args in [
            &[
                "-f",
                "x.txt",
                "init",
                "--coverage-format",
                "lcov",
                "--coverage-report",
                "cover/lcov.info",
            ][..],
            &[
                "init",
                "--coverage-format",
                "lcov",
                "--coverage-report",
                "cover/lcov.info",
                "--exfile=x.txt",
            ][..],
        ] {
            let tmp = TestDir::new();
            let cwd = tmp.dir("proj");
            let output = excuse(&cwd, args);
            assert_eq!(output.code, OK, "{args:?}: {}", output.stderr);
            assert_eq!(read(&tmp.path("proj/x.txt")), WRITTEN, "{args:?}");
            assert!(!exists(&tmp.path("proj/test-excuses.txt")), "{args:?}");
        }
    }

    #[test]
    fn missing_options_in_text() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        for (args, message) in [
            (
                &["init"][..],
                "missing --coverage-format and --coverage-report",
            ),
            (
                &["init", "--coverage-report", "cover/lcov.info"][..],
                "missing --coverage-format",
            ),
            (
                &["init", "--coverage-format", "lcov"][..],
                "missing --coverage-report",
            ),
        ] {
            let output = excuse(&cwd, args);
            assert_eq!(output.code, CANNOT_RUN, "{args:?}");
            assert_eq!(output.stdout, "", "{args:?}");
            assert_eq!(
                output.stderr,
                format!("error: {message}\n{}", how_to_fix(&["invalid_arguments"])),
                "{args:?}"
            );
        }
        assert!(!exists(&tmp.path("proj/test-excuses.txt")));
    }

    #[test]
    fn missing_options_in_json() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let output = excuse(&cwd, &["init", "--format", "json"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "invalid_arguments",
                "message": "missing --coverage-format and --coverage-report",
                "details": {},
            }})
        );
    }

    #[test]
    fn unknown_and_empty_values_are_checked_by_the_core() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        for (args, message) in [
            (
                &[
                    "init",
                    "--coverage-format",
                    "cobertura",
                    "--coverage-report",
                    "c.xml",
                ][..],
                r#"unknown coverage format "cobertura", supported formats: lcov"#,
            ),
            (
                &["init", "--coverage-format=", "--coverage-report", "c.info"][..],
                r#"unknown coverage format "", supported formats: lcov"#,
            ),
            (
                &["init", "--coverage-format", "lcov", "--coverage-report="][..],
                "--coverage-report is empty",
            ),
            (
                &[
                    "init",
                    "--coverage-format",
                    "lcov",
                    "--coverage-report",
                    "c.info",
                    "--coverage-command=",
                ][..],
                "--coverage-command is empty",
            ),
            (
                &[
                    "init",
                    "--coverage-format",
                    "lcov",
                    "--coverage-report",
                    "c.info",
                    "--coverage-command",
                    "",
                ][..],
                "--coverage-command is empty",
            ),
        ] {
            let output = excuse(&cwd, args);
            assert_eq!(output.code, CANNOT_RUN, "{args:?}");
            assert_eq!(
                output.stderr,
                format!("error: {message}\n{}", how_to_fix(&["invalid_arguments"])),
                "{args:?}"
            );
        }
        assert!(!exists(&tmp.path("proj/test-excuses.txt")));
    }

    #[test]
    fn existing_excuse_file() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj/lib");
        tmp.file("proj/excuses.txt", "kept\n");
        let args = [
            "init",
            "-f",
            "../excuses.txt",
            "--coverage-format",
            "lcov",
            "--coverage-report",
            "cover/lcov.info",
        ];
        let output = excuse(&cwd, &args);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "error: excuse file ../excuses.txt already exists\n{}",
                how_to_fix(&["excuse_file_exists"])
            )
        );

        let mut json_args = args.to_vec();
        json_args.extend_from_slice(&["--format", "json"]);
        let output = excuse(&cwd, &json_args);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "excuse_file_exists",
                "message": format!("excuse file {} already exists", tmp.path("proj/excuses.txt")),
                "details": {"path": tmp.path("proj/excuses.txt")},
            }})
        );
        assert_eq!(read(&tmp.path("proj/excuses.txt")), "kept\n");
    }

    #[test]
    fn repeated_option_is_a_usage_error() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        let output = excuse(
            &cwd,
            &[
                "init",
                "--coverage-format",
                "lcov",
                "--coverage-format",
                "lcov",
                "--coverage-report",
                "cover/lcov.info",
            ],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert!(
            output.stderr.contains("--coverage-format"),
            "{}",
            output.stderr
        );
        assert!(!exists(&tmp.path("proj/test-excuses.txt")));
    }

    #[test]
    fn help_lists_the_options() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["init", "--help"]);
        assert_eq!(output.code, OK);
        for option in [
            "--coverage-format",
            "--coverage-report",
            "--coverage-command",
            "--all-defaults",
        ] {
            assert!(output.stdout.contains(option), "{}", output.stdout);
        }
        let output = excuse(&tmp.dir("empty"), &["--help"]);
        assert!(output.stdout.contains("init"), "{}", output.stdout);
    }

    #[test]
    fn the_new_file_is_used_by_the_other_commands() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("proj");
        tmp.file("proj/lib/a.ex", SOURCE);
        let output = excuse(
            &cwd,
            &[
                "init",
                "--coverage-format",
                "lcov",
                "--coverage-report",
                "cover/lcov.info",
            ],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);

        let output = excuse(&tmp.path("proj/lib"), &["check"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            output.stderr,
            format!(
                "error: coverage report ../cover/lcov.info not found\n{}",
                how_to_fix(&["report_not_found"])
            )
        );

        let output = excuse(&cwd, &["add", "--force", "lib/a.ex:2-3", "a reason"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        tmp.file("proj/cover/lcov.info", REPORT);
        let output = excuse(&cwd, &["check"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            read(&tmp.path("proj/test-excuses.txt")),
            format!("{WRITTEN}\nlib/a.ex\n:2-3       {A_B} a reason\n")
        );
    }
}

mod show_command {
    use super::*;
    use crate::show::{Pages, ShowOptions, Snippets, show};
    use crate::show_text::render_show;
    use std::num::NonZeroU32;

    // `lib/a.ex` holds 20 numbered lines; the entries excuse lines 10-12 of it,
    // then lines 1-2 of seven other files that do not exist.
    fn shown_project() -> TestDir {
        let source: String = (1..=20).map(|n| format!("line {n}\n")).collect();
        let hash = crate::excuse_hasher::from_bytes(source.as_bytes())
            .hash_range((10, 12))
            .expect("a hash");
        let mut body = format!("lib/a.ex:10-12 {hash} the first reason\n");
        for n in 1..=7 {
            body.push_str(&format!("lib/missing{n}.ex:1-2 000000000000 reason {n}\n"));
        }
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", source);
        tmp.file("proj/test-excuses.txt", format!("{FRONTMATTER}{body}"));
        tmp
    }

    fn page(page: u32, per_page: u32) -> Pages {
        Pages::Page {
            page: NonZeroU32::new(page).expect("a page"),
            per_page: NonZeroU32::new(per_page).expect("a page size"),
        }
    }

    fn core_options(cwd: &str) -> ShowOptions {
        ShowOptions {
            cwd: cwd.to_string(),
            exfile: None,
            paths: Vec::new(),
            snippets: Some(Snippets { context: 3 }),
            pages: page(1, 5),
        }
    }

    fn core_text(options: &ShowOptions, line_numbers: bool) -> String {
        render_show(
            &show(options, &mut |_| {}).expect("the core show"),
            line_numbers,
        )
    }

    #[test]
    fn defaults() {
        let tmp = shown_project();
        let cwd = tmp.path("proj");
        let output = excuse(&cwd, &["show"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert_eq!(output.stdout, core_text(&core_options(&cwd), true));
        assert!(
            output.stdout.contains("   7 | line 7\n"),
            "{}",
            output.stdout
        );
        assert!(
            output
                .stdout
                .ends_with("Page 1 of 2 (entries 1-5 of 8). Next: --page 2\n"),
            "{}",
            output.stdout
        );
    }

    #[test]
    fn context() {
        let tmp = shown_project();
        let cwd = tmp.path("proj");
        for args in [
            &["show", "-C", "0"][..],
            &["show", "--context", "0"][..],
            &["show", "--context=0"][..],
        ] {
            let output = excuse(&cwd, args);
            assert_eq!(output.code, OK, "{args:?}: {}", output.stderr);
            assert_eq!(
                output.stdout,
                core_text(
                    &ShowOptions {
                        snippets: Some(Snippets { context: 0 }),
                        ..core_options(&cwd)
                    },
                    true
                ),
                "{args:?}"
            );
        }
        let output = excuse(&cwd, &["show", "-C", "1"]);
        assert!(
            output.stdout.contains("   9 | line 9\n  10 > line 10\n"),
            "{}",
            output.stdout
        );
    }

    #[test]
    fn no_line_numbers() {
        let tmp = shown_project();
        let cwd = tmp.path("proj");
        let output = excuse(&cwd, &["show", "--no-line-numbers"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stdout, core_text(&core_options(&cwd), false));
        assert!(output.stdout.contains("  > line 10\n"), "{}", output.stdout);
    }

    #[test]
    fn no_snippets() {
        let tmp = shown_project();
        let cwd = tmp.path("proj");
        let expected = core_text(
            &ShowOptions {
                snippets: None,
                ..core_options(&cwd)
            },
            true,
        );
        for args in [
            &["show", "--no-snippets"][..],
            &["show", "--no-snippets", "-C", "1", "--no-line-numbers"][..],
        ] {
            let output = excuse(&cwd, args);
            assert_eq!(output.code, OK, "{args:?}: {}", output.stderr);
            assert_eq!(output.stdout, expected, "{args:?}");
        }
        assert!(!expected.contains("line 10"), "{expected}");
    }

    #[test]
    fn pages() {
        let tmp = shown_project();
        let cwd = tmp.path("proj");
        let output = excuse(&cwd, &["show", "--page", "2"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            core_text(
                &ShowOptions {
                    pages: page(2, 5),
                    ..core_options(&cwd)
                },
                true
            )
        );
        assert!(
            output.stdout.ends_with("Page 2 of 2 (entries 6-8 of 8).\n"),
            "{}",
            output.stdout
        );

        let output = excuse(&cwd, &["show", "--per-page", "3", "--page", "2"]);
        assert_eq!(
            output.stdout,
            core_text(
                &ShowOptions {
                    pages: page(2, 3),
                    ..core_options(&cwd)
                },
                true
            )
        );

        let output = excuse(&cwd, &["show", "--page", "9"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stdout, "No page 9, there are 2.\n");
    }

    #[test]
    fn all() {
        let tmp = shown_project();
        let cwd = tmp.path("proj");
        let output = excuse(&cwd, &["show", "--all"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            core_text(
                &ShowOptions {
                    pages: Pages::All,
                    ..core_options(&cwd)
                },
                true
            )
        );
        assert!(
            output.stdout.ends_with("\n8 entries.\n"),
            "{}",
            output.stdout
        );
    }

    #[test]
    fn paths() {
        let tmp = shown_project();
        let cwd = tmp.dir("proj/lib");
        let output = excuse(&cwd, &["show", "a.ex", "missing3.ex", "nothing"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            core_text(
                &ShowOptions {
                    paths: vec![
                        "a.ex".to_string(),
                        "missing3.ex".to_string(),
                        "nothing".to_string()
                    ],
                    ..core_options(&cwd)
                },
                true
            )
        );
        assert!(
            output.stdout.starts_with("a.ex:10-12\n"),
            "{}",
            output.stdout
        );

        let output = excuse(&cwd, &["show", "nothing"]);
        assert_eq!(output.code, OK);
        assert_eq!(output.stdout, "No entries.\n");
    }

    #[test]
    fn paths_and_options_mix_in_any_order() {
        let tmp = shown_project();
        let cwd = tmp.path("proj");
        let output = excuse(&cwd, &["show", "lib/a.ex", "-C", "0", "--no-line-numbers"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stdout,
            "lib/a.ex:10-12\n  line: 6\n  reason: the first reason\n\n  > line 10\n  > line 11\n  > line 12\n\nPage 1 of 1 (entry 1 of 1).\n"
        );
    }

    #[test]
    fn states_do_not_change_the_exit_code() {
        let tmp = shown_project();
        let output = excuse(&tmp.path("proj"), &["show", "--all", "-C", "0"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert!(
            output
                .stdout
                .contains("  state: missing_file, no such file\n"),
            "{}",
            output.stdout
        );
    }

    #[test]
    fn json_lists_every_entry_without_code() {
        let tmp = shown_project();
        let cwd = tmp.path("proj");
        let expected = serde_json::to_value(
            show(
                &ShowOptions {
                    snippets: None,
                    pages: Pages::All,
                    ..core_options(&cwd)
                },
                &mut |_| {},
            )
            .expect("the core show"),
        )
        .expect("encoding");
        assert_eq!(expected["entries"].as_array().map(Vec::len), Some(8));
        for args in [
            &["--format", "json", "show"][..],
            &[
                "show",
                "--format=json",
                "-C",
                "1",
                "--page",
                "2",
                "--per-page",
                "1",
                "--no-line-numbers",
            ][..],
            &["show", "--format", "json", "--all", "--no-snippets"][..],
        ] {
            let output = excuse(&cwd, args);
            assert_eq!(output.code, OK, "{args:?}: {}", output.stderr);
            assert_eq!(output.stderr, "", "{args:?}");
            assert_eq!(json_line(&output.stdout), expected, "{args:?}");
        }
    }

    #[test]
    fn json_with_paths() {
        let tmp = shown_project();
        let output = excuse(
            &tmp.path("proj"),
            &["show", "--format", "json", "lib/missing2.ex"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            json_line(&output.stdout),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "entries": [{
                    "line": 8,
                    "range": "lib/missing2.ex:1-2",
                    "path": "lib/missing2.ex",
                    "start": 1,
                    "end": 2,
                    "hash": "000000000000",
                    "reason": "reason 2",
                }],
            })
        );
    }

    #[test]
    fn json_reads_no_source() {
        let tmp = shown_project();
        let _lock = crate::test_support::Locked::new(&tmp.path("proj/lib/a.ex"));
        let output = excuse(&tmp.path("proj"), &["--format", "json", "show"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        let output = excuse(&tmp.path("proj"), &["show"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert!(
            output.stderr.starts_with("error: cannot read lib/a.ex"),
            "{}",
            output.stderr
        );
    }

    #[test]
    fn warnings_go_to_stderr_in_text_only() {
        let tmp = shown_project();
        let excuses = std::fs::read_to_string(tmp.path("proj/test-excuses.txt")).expect("reading");
        tmp.file(
            "proj/test-excuses.txt",
            excuses.replacen("+++\n", "+++\nfoo = 1\n", 1),
        );
        let output = excuse(&tmp.path("proj"), &["show", "--no-snippets"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(
            output.stderr,
            "warning: unknown key `foo` in the frontmatter of the excuse file\n"
        );
        let output = excuse(&tmp.path("proj"), &["--format", "json", "show"]);
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn the_exfile_option() {
        let tmp = shown_project();
        std::fs::rename(
            tmp.path("proj/test-excuses.txt"),
            tmp.path("proj/other.txt"),
        )
        .expect("renaming the excuse file");
        let output = excuse(
            &tmp.path("proj"),
            &["show", "-f", "other.txt", "--no-snippets"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert!(
            output.stdout.starts_with("lib/a.ex:10-12\n"),
            "{}",
            output.stdout
        );
    }

    #[test]
    fn no_excuse_file() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["show"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert!(
            output
                .stderr
                .starts_with("error: no test-excuses.txt found"),
            "{}",
            output.stderr
        );
    }

    #[test]
    fn argument_errors() {
        let tmp = shown_project();
        for (args, named) in [
            (&["show", "--page", "0"][..], "--page"),
            (&["show", "--per-page", "0"][..], "--per-page"),
            (&["show", "--page", "x"][..], "--page"),
            (&["show", "--page", "-1"][..], "--page"),
            (&["show", "-C", "-1"][..], "--context"),
            (&["show", "-C", "x"][..], "--context"),
            (&["show", "--all", "--page", "2"][..], "--page"),
            (&["show", "--all", "--per-page", "2"][..], "--per-page"),
            (&["show", "--page", "1", "--page", "2"][..], "--page"),
            (&["show", "--all", "--all"][..], "--all"),
            (
                &["show", "--no-snippets", "--no-snippets"][..],
                "--no-snippets",
            ),
        ] {
            let output = excuse(&tmp.path("proj"), args);
            assert_eq!(output.code, CANNOT_RUN, "{args:?}");
            assert_eq!(output.stdout, "", "{args:?}");
            assert!(output.stderr.contains(named), "{args:?}: {}", output.stderr);

            let mut json_args = vec!["--format", "json"];
            json_args.extend_from_slice(args);
            let output = excuse(&tmp.path("proj"), &json_args);
            assert_eq!(output.code, CANNOT_RUN, "{json_args:?}");
            assert_eq!(
                json_line(&output.stderr)["error"]["code"],
                json!("invalid_arguments"),
                "{json_args:?}"
            );
        }
    }
}

mod check_run_coverage {
    use super::*;

    const WRITE_REPORT: &str = "mkdir -p cover && cp lcov.src cover/lcov.info";
    const TAIL: &str = "End of the output of the coverage command:";

    fn frontmatter(command: &str) -> String {
        format!(
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\ncoverage_command = \"{command}\"\n+++\n"
        )
    }

    fn coverage_project(command: &str) -> TestDir {
        let tmp = TestDir::new();
        tmp.file("proj/lib/a.ex", SOURCE);
        tmp.file("proj/lcov.src", REPORT);
        tmp.file("proj/test-excuses.txt", frontmatter(command));
        tmp
    }

    fn start_line(command: &str) -> String {
        format!("running the coverage command: {command}\n")
    }

    fn exists(path: &str) -> bool {
        std::fs::exists(path).expect("looking at the path")
    }

    #[test]
    fn text_output_goes_to_stdout_and_the_start_line_to_stderr() {
        let command = format!("echo running tests; {WRITE_REPORT}");
        let tmp = coverage_project(&command);
        let cwd = tmp.path("proj");
        let output = excuse(&cwd, &["check", "--run-coverage"]);
        assert_eq!(output.code, PROBLEMS_FOUND, "{}", output.stderr);
        assert_eq!(output.stderr, start_line(&command));
        assert_eq!(output.stdout, render_check(&core_response(&cwd)));
    }

    #[test]
    fn json_output_goes_to_stdout_and_stderr_stays_empty() {
        let tmp = coverage_project(&format!("echo running tests; {WRITE_REPORT}"));
        let cwd = tmp.path("proj");
        let output = excuse(&cwd, &["--format", "json", "check", "--run-coverage"]);
        assert_eq!(output.code, PROBLEMS_FOUND, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert_eq!(
            json_line(&output.stdout),
            serde_json::to_value(core_response(&cwd)).expect("encoding")
        );
    }

    #[test]
    fn a_passing_check_exits_ok() {
        let tmp = coverage_project(WRITE_REPORT);
        tmp.file(
            "proj/test-excuses.txt",
            format!("{}lib/a.ex:2-3 {A_B} a reason\n", frontmatter(WRITE_REPORT)),
        );
        let output = excuse(&tmp.path("proj"), &["check", "--run-coverage"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, start_line(WRITE_REPORT));
    }

    #[test]
    fn a_command_spanning_lines_is_printed_as_written() {
        let tmp = coverage_project("true\\nexit 4");
        let output = excuse(&tmp.path("proj"), &["check", "--run-coverage"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            output.stderr,
            format!(
                "{}error: the coverage command failed with exit code 4\n{}",
                start_line("true\nexit 4"),
                how_to_fix(&["coverage_command_failed"])
            )
        );
    }

    #[test]
    fn failing_command_in_text() {
        let tmp = coverage_project("echo 1 failure; exit 3");
        let output = excuse(&tmp.path("proj"), &["check", "--run-coverage"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "{}error: the coverage command failed with exit code 3\n{}\n{TAIL}\n1 failure\n",
                start_line("echo 1 failure; exit 3"),
                how_to_fix(&["coverage_command_failed"])
            )
        );
    }

    #[test]
    fn failing_command_without_output_in_text() {
        let tmp = coverage_project("exit 3");
        let output = excuse(&tmp.path("proj"), &["check", "--run-coverage"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            output.stderr,
            format!(
                "{}error: the coverage command failed with exit code 3\n{}",
                start_line("exit 3"),
                how_to_fix(&["coverage_command_failed"])
            )
        );
    }

    #[test]
    fn only_the_end_of_the_output_is_printed() {
        let tmp = coverage_project("seq 1 30; exit 1");
        let output = excuse(&tmp.path("proj"), &["check", "--run-coverage"]);
        assert_eq!(output.code, CANNOT_RUN);
        let kept: Vec<String> = (11..=30).map(|n| n.to_string()).collect();
        assert_eq!(
            output.stderr,
            format!(
                "{}error: the coverage command failed with exit code 1\n{}\n{TAIL}\n\u{2026} 10 earlier lines left out\n{}\n",
                start_line("seq 1 30; exit 1"),
                how_to_fix(&["coverage_command_failed"]),
                kept.join("\n")
            )
        );
    }

    #[test]
    fn failing_command_in_json_is_the_error_alone() {
        let tmp = coverage_project("echo 1 failure; exit 3");
        let output = excuse(
            &tmp.path("proj"),
            &["check", "--run-coverage", "--format=json"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "coverage_command_failed",
                "message": "the coverage command failed with exit code 3",
                "details": {
                    "command": "echo 1 failure; exit 3",
                    "exit_code": 3,
                    "signal": null,
                    "cause": null,
                    "output": "1 failure",
                },
            }})
        );
    }

    #[test]
    fn output_without_a_final_newline() {
        let tmp = coverage_project("printf 'no final newline'; exit 1");
        let output = excuse(&tmp.path("proj"), &["check", "--run-coverage"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            output.stderr,
            format!(
                "{}error: the coverage command failed with exit code 1\n{}\n{TAIL}\nno final newline\n",
                start_line("printf 'no final newline'; exit 1"),
                how_to_fix(&["coverage_command_failed"])
            )
        );

        let output = excuse(
            &tmp.path("proj"),
            &["check", "--run-coverage", "--format", "json"],
        );
        assert_eq!(
            json_line(&output.stderr)["error"]["details"]["output"],
            json!("no final newline")
        );
    }

    #[test]
    fn coverage_command_not_configured() {
        let tmp = project("");
        let output = excuse(&tmp.path("proj"), &["check", "--run-coverage"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "error: the excuse file does not configure a coverage command, add coverage_command to its frontmatter\n{}",
                how_to_fix(&["coverage_command_not_configured"])
            )
        );
    }

    #[test]
    fn report_not_updated_is_named_relative_to_the_current_directory() {
        let tmp = coverage_project("true");
        let output = excuse(&tmp.dir("proj/lib"), &["check", "--run-coverage"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            output.stderr,
            format!(
                "{}error: the coverage command did not write the coverage report ../cover/lcov.info\n{}",
                start_line("true"),
                how_to_fix(&["coverage_report_not_updated"])
            )
        );

        let output = excuse(
            &tmp.path("proj/lib"),
            &["check", "--run-coverage", "--format", "json"],
        );
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "coverage_report_not_updated",
                "message": format!(
                    "the coverage command did not write the coverage report {}",
                    tmp.path("proj/cover/lcov.info")
                ),
                "details": {"path": tmp.path("proj/cover/lcov.info"), "output": null},
            }})
        );
    }

    #[test]
    fn report_not_updated_prints_the_end_of_the_output() {
        let tmp = coverage_project("echo coverage written to other/lcov.info");
        let output = excuse(&tmp.path("proj"), &["check", "--run-coverage"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(
            output.stderr,
            format!(
                "{}error: the coverage command did not write the coverage report cover/lcov.info\n{}\n{TAIL}\ncoverage written to other/lcov.info\n",
                start_line("echo coverage written to other/lcov.info"),
                how_to_fix(&["coverage_report_not_updated"])
            )
        );
    }

    #[test]
    fn warnings_come_before_the_start_line() {
        let command = format!("echo running tests; {WRITE_REPORT}");
        let tmp = coverage_project(WRITE_REPORT);
        tmp.file(
            "proj/test-excuses.txt",
            format!(
                "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n\
                 coverage_command = \"{command}\"\nfoo = 1\n+++\n"
            ),
        );
        let output = excuse(&tmp.path("proj"), &["check", "--run-coverage"]);
        assert_eq!(output.code, PROBLEMS_FOUND, "{}", output.stderr);
        assert_eq!(
            output.stderr,
            format!(
                "warning: unknown key `foo` in the frontmatter of the excuse file\n{}",
                start_line(&command)
            )
        );

        let output = excuse(
            &tmp.path("proj"),
            &["check", "--run-coverage", "--format", "json"],
        );
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn without_the_option_the_command_does_not_run() {
        let tmp = coverage_project("touch ran");
        tmp.file("proj/cover/lcov.info", REPORT);
        let output = excuse(&tmp.path("proj"), &["check"]);
        assert_eq!(output.code, PROBLEMS_FOUND, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert!(!exists(&tmp.path("proj/ran")));
    }

    #[test]
    fn the_option_belongs_to_check() {
        let tmp = coverage_project("touch ran");
        tmp.file("proj/cover/lcov.info", REPORT);
        for args in [
            &["--run-coverage", "check"][..],
            &["add", "--run-coverage", "lib/a.ex:2", "a reason"][..],
            &["relocate", "--run-coverage"][..],
        ] {
            let output = excuse(&tmp.path("proj"), args);
            assert_eq!(output.code, CANNOT_RUN, "{args:?}");
            assert!(
                output.stderr.contains("--run-coverage"),
                "{args:?}: {}",
                output.stderr
            );
        }
        assert!(!exists(&tmp.path("proj/ran")));
    }

    #[test]
    fn help_of_check_lists_the_option() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["check", "--help"]);
        assert_eq!(output.code, OK);
        assert!(
            output.stdout.contains("--run-coverage"),
            "{}",
            output.stdout
        );
    }
}

mod hook_receive {
    use super::*;
    use crate::mailbox;
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    const EVENT: [&str; 3] = ["hook", "claude-code", "receive"];

    struct FailingReader;

    impl std::io::Read for FailingReader {
        fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("the pipe broke"))
        }
    }

    // `proj` is the current directory, without an excuse file; `temp` stands for
    // the temporary directory of the system.
    struct Setup {
        tmp: TestDir,
        uid: u32,
    }

    impl Setup {
        fn new() -> Setup {
            let tmp = TestDir::new();
            tmp.dir("proj");
            tmp.dir("temp");
            let uid = fs::metadata(tmp.path(""))
                .expect("reading the test directory")
                .uid();
            Setup { tmp, uid }
        }

        fn root(&self) -> String {
            self.tmp.path(&format!("temp/excuse-{}", self.uid))
        }

        fn mailbox(&self, id: &str) -> String {
            format!("{}/claude-code/{id}/mailbox", self.root())
        }

        fn post(&self, id: &str, message: &str) {
            fs::create_dir_all(format!("{}/claude-code/{id}", self.root()))
                .expect("creating the session directory");
            fs::set_permissions(self.root(), fs::Permissions::from_mode(0o700))
                .expect("setting the mode");
            mailbox::post(&self.mailbox(id), message).expect("posting a message");
        }

        fn pending(&self, id: &str) -> Vec<String> {
            mailbox::take(&self.mailbox(id)).expect("taking the messages left")
        }

        fn run_reading(&self, args: &[&str], stdin: &mut dyn std::io::Read) -> Output {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let mut argv = vec!["excuse"];
            argv.extend_from_slice(args);
            let code = run_with(
                argv,
                &self.tmp.path("proj"),
                &self.tmp.path("temp"),
                stdin,
                &mut stdout,
                &mut stderr,
            );
            Output {
                code,
                stdout: String::from_utf8(stdout).expect("UTF-8 on stdout"),
                stderr: String::from_utf8(stderr).expect("UTF-8 on stderr"),
            }
        }

        fn run(&self, args: &[&str], input: &str) -> Output {
            self.run_reading(args, &mut input.as_bytes())
        }

        fn submit(&self, id: &str) -> Output {
            self.run(
                &EVENT,
                &format!(r#"{{"session_id":"{id}","prompt":"go on"}}"#),
            )
        }
    }

    fn context_answer(context: &str) -> Value {
        json!({
            "hookSpecificOutput": {
                "hookEventName": "UserPromptSubmit",
                "additionalContext": context,
            }
        })
    }

    fn assert_answer(output: &Output, expected: Value) {
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert_eq!(json_line(&output.stdout), expected);
    }

    fn assert_system_message(output: &Output, message: &str) {
        assert_answer(output, json!({"systemMessage": message}));
    }

    #[test]
    fn no_message_gives_no_answer() {
        let setup = Setup::new();
        let output = setup.submit("abc");
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stdout, "");
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn pending_messages_are_the_additional_context() {
        let setup = Setup::new();
        setup.post("abc", "first\n");
        setup.post("abc", "second \"quoted\"\r\n");
        let output = setup.submit("abc");
        assert_answer(&output, context_answer("first\n\nsecond \"quoted\""));
        assert_eq!(setup.pending("abc"), Vec::<String>::new());
    }

    #[test]
    fn an_empty_message_gives_an_empty_context() {
        let setup = Setup::new();
        setup.post("abc", "");
        assert_answer(&setup.submit("abc"), context_answer(""));
    }

    #[test]
    fn the_format_and_the_excuse_file_options_change_nothing() {
        for options in [
            &["--format", "json"][..],
            &["--format", "text"][..],
            &["--exfile", "missing.txt"][..],
        ] {
            let setup = Setup::new();
            setup.post("abc", "hello");
            let mut args = EVENT.to_vec();
            args.extend_from_slice(options);
            let output = setup.run(&args, r#"{"session_id":"abc"}"#);
            assert_answer(&output, context_answer("hello"));
        }
    }

    #[test]
    fn invalid_input_is_a_system_message() {
        let setup = Setup::new();
        let output = setup.run(&EVENT, r#"{"prompt":"go on"}"#);
        assert_system_message(
            &output,
            "excuse: invalid input from Claude Code\n  caused by: no session_id string\n\nhow to fix it:\n  excuse explain hook_input_invalid",
        );
    }

    #[test]
    fn empty_input_is_not_json() {
        let setup = Setup::new();
        let expected = serde_json::from_str::<Value>("").expect_err("empty input");
        assert_system_message(
            &setup.run(&EVENT, ""),
            &format!(
                "excuse: invalid input from Claude Code\n  caused by: not JSON: {expected}\n\nhow to fix it:\n  excuse explain hook_input_invalid"
            ),
        );
    }

    #[test]
    fn unreadable_input_is_a_system_message() {
        let setup = Setup::new();
        let output = setup.run_reading(&EVENT, &mut FailingReader);
        assert_system_message(
            &output,
            "excuse: invalid input from Claude Code\n  caused by: cannot read the input: the pipe broke\n\nhow to fix it:\n  excuse explain hook_input_invalid",
        );
    }

    #[test]
    fn a_refused_directory_is_a_system_message_with_a_relative_path() {
        let setup = Setup::new();
        setup.post("abc", "kept");
        fs::set_permissions(setup.root(), fs::Permissions::from_mode(0o777))
            .expect("setting the mode");
        let output = setup.submit("abc");
        assert_system_message(
            &output,
            &format!(
                "excuse: cannot use the state of the hook at ../temp/excuse-{}\n  caused by: can be written by other users\n\nhow to fix it:\n  excuse explain hook_state_unusable",
                setup.uid
            ),
        );
        assert_eq!(setup.pending("abc"), ["kept"]);
    }

    #[test]
    fn errors_are_a_system_message_even_when_json_is_asked() {
        let setup = Setup::new();
        let mut args = EVENT.to_vec();
        args.extend_from_slice(&["--format", "json"]);
        let output = setup.run(&args, "{}");
        assert_system_message(
            &output,
            "excuse: invalid input from Claude Code\n  caused by: no session_id string\n\nhow to fix it:\n  excuse explain hook_input_invalid",
        );
    }

    #[test]
    fn argument_errors_exit_with_cannot_run_before_reading_the_input() {
        for args in [
            &["hook"][..],
            &["hook", "claude-code"][..],
            &["hook", "claude-code", "user-prompt-submit"][..],
            &["hook", "claude-code", "Receive"][..],
            &["hook", "claude-code", "receive", "extra"][..],
            &["hook", "claude_code", "receive"][..],
            &["hook", "codex", "receive"][..],
        ] {
            let setup = Setup::new();
            let output = setup.run_reading(args, &mut FailingReader);
            assert_eq!(output.code, CANNOT_RUN, "args {args:?}");
            assert_eq!(output.stdout, "", "args {args:?}");
            assert!(!output.stderr.is_empty(), "args {args:?}");
            assert!(!fs::exists(setup.root()).expect("looking"), "args {args:?}");
        }
    }

    #[test]
    fn a_mistyped_event_is_named_in_the_message() {
        let setup = Setup::new();
        let output = setup.run(&["hook", "claude-code", "recieve"], "{}");
        assert_eq!(output.code, CANNOT_RUN);
        assert!(output.stderr.contains("recieve"), "{}", output.stderr);
    }

    #[test]
    fn the_other_commands_do_not_read_the_input() {
        let tmp = excused_project();
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code = run_with(
            ["excuse", "check"],
            &tmp.path("proj"),
            &tmp.dir("temp"),
            &mut FailingReader,
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(code, OK, "{}", String::from_utf8_lossy(&stderr));
    }
}

mod hook_check {
    use super::*;
    use crate::mailbox;
    use crate::test_support::{Locked, committed_repo};
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    const CHECK: [&str; 3] = ["hook", "claude-code", "check"];
    const CLASSIC: [&str; 9] = [
        "hook",
        "claude-code",
        "check",
        "--max-blocks",
        "5",
        "--on-unchanged",
        "release",
        "--on-error",
        "release",
    ];
    const PROBLEMS_INTRO: &str = "excuse check found problems in the coverage of the code. Test or remove the uncovered code and fix the entries; excuse only what no test can reach.";
    const ERROR_INTRO: &str = "excuse check --run-coverage could not run, so the coverage of the code is not checked. Fix it if it belongs to the current work, otherwise report it.";
    const REPEATED_PROBLEMS: &str =
        "The working tree did not change since the last check: these are its problems again.";
    const WAY_OUT_RELEASE: &str =
        "If you cannot fix the problems, explain why and end your turn without changing files.";
    const WAY_OUT_REPEAT: &str = "If you cannot fix the problems, report why.";
    const COVERAGE: &str =
        "echo running tests; echo warming up >&2; mkdir -p cover && cp lcov.src cover/lcov.info";
    const STOP_INPUT: &str =
        r#"{"session_id":"abc","hook_event_name":"Stop","stop_hook_active":false}"#;
    const CONTINUED_INPUT: &str =
        r#"{"session_id":"abc","hook_event_name":"Stop","stop_hook_active":true}"#;

    fn excuse_file(command: &str, entries: &str) -> String {
        format!(
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\ncoverage_command = \"{command}\"\n+++\n{entries}"
        )
    }

    struct Setup {
        tmp: TestDir,
        uid: u32,
    }

    impl Setup {
        fn repo(excuses: &str) -> Setup {
            let tmp = TestDir::new();
            committed_repo(
                &tmp,
                "proj",
                &[
                    ("lib/a.ex", SOURCE),
                    ("lcov.src", REPORT),
                    (".gitignore", "cover/\n"),
                    ("test-excuses.txt", excuses),
                ],
            );
            tmp.dir("temp");
            let uid = fs::metadata(tmp.path(""))
                .expect("reading the test directory")
                .uid();
            Setup { tmp, uid }
        }

        fn cwd(&self) -> String {
            self.tmp.path("proj")
        }

        fn session(&self) -> String {
            self.tmp
                .path(&format!("temp/excuse-{}/claude-code/abc", self.uid))
        }

        fn run(&self, args: &[&str]) -> Output {
            self.run_input(args, STOP_INPUT)
        }

        fn run_input(&self, args: &[&str], input: &str) -> Output {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let mut argv = vec!["excuse"];
            argv.extend_from_slice(args);
            let code = run_with(
                argv,
                &self.cwd(),
                &self.tmp.path("temp"),
                &mut input.as_bytes(),
                &mut stdout,
                &mut stderr,
            );
            Output {
                code,
                stdout: String::from_utf8(stdout).expect("UTF-8 on stdout"),
                stderr: String::from_utf8(stderr).expect("UTF-8 on stderr"),
            }
        }

        fn change_tree(&self) {
            let n = fs::read_dir(self.cwd())
                .expect("listing the project")
                .count();
            self.tmp.file(&format!("proj/work{n}.txt"), "work\n");
        }

        fn next_turn_context(&self) -> String {
            let next_turn = self.run(&["hook", "claude-code", "receive"]);
            answer(&next_turn)["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .expect("the posted message")
                .to_string()
        }
    }

    fn answer(output: &Output) -> Value {
        assert_eq!(output.code, OK, "{}", output.stderr);
        json_line(&output.stdout)
    }

    fn assert_no_answer(output: &Output) {
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stdout, "");
    }

    fn check_text(cwd: &str) -> String {
        render_check(&core_response(cwd))
            .trim_end_matches('\n')
            .to_string()
    }

    fn problems_reason(cwd: &str, line: &str) -> String {
        format!("{PROBLEMS_INTRO}\n{line}\n\n{}", check_text(cwd))
    }

    fn assert_argument_error(output: &Output, option: &str) {
        assert_eq!(output.code, CANNOT_RUN, "{output:?}");
        assert_eq!(output.stdout, "");
        assert!(output.stderr.contains(option), "{}", output.stderr);
    }

    #[test]
    fn by_default_the_limit_is_20_and_an_unchanged_tree_is_repeated() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        let output = setup.run(&CHECK);
        assert_eq!(
            answer(&output),
            json!({
                "decision": "block",
                "reason": problems_reason(
                    &setup.cwd(),
                    &format!("You were sent back 1 of 20 times, at most 19 more times. {WAY_OUT_REPEAT}")
                ),
            })
        );
        assert_eq!(output.stderr, "", "the output of the command is kept out");
        let repeated = setup.run_input(&CHECK, CONTINUED_INPUT);
        assert_eq!(
            answer(&repeated)["reason"],
            format!(
                "{PROBLEMS_INTRO}\n{REPEATED_PROBLEMS}\nYou were sent back 2 of 20 times, at most 18 more times. {WAY_OUT_REPEAT}\n\n{}",
                check_text(&setup.cwd())
            )
        );
    }

    #[test]
    fn by_default_an_error_sends_the_agent_back() {
        let setup = Setup::repo(&excuse_file("echo boom; exit 3", ""));
        assert_eq!(
            answer(&setup.run(&CHECK)),
            json!({
                "decision": "block",
                "reason": format!(
                    "{ERROR_INTRO}\nYou were sent back 1 of 20 times, at most 19 more times.\n\nerror: the coverage command failed with exit code 3\n\nhow to fix it:\n  excuse explain coverage_command_failed\n\nEnd of the output of the coverage command:\nboom"
                ),
            })
        );
    }

    #[test]
    fn the_setup_of_the_first_hook() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        assert_eq!(
            answer(&setup.run(&CLASSIC)),
            json!({
                "decision": "block",
                "reason": problems_reason(
                    &setup.cwd(),
                    &format!("You were sent back 1 of 5 times, at most 4 more times. {WAY_OUT_RELEASE}")
                ),
            })
        );
        assert_no_answer(&setup.run_input(&CLASSIC, CONTINUED_INPUT));
    }

    #[test]
    fn a_released_error_tells_the_user_now_and_the_agent_next_turn() {
        let setup = Setup::repo(&excuse_file("echo boom; exit 3", ""));
        let output = setup.run(&CLASSIC);
        assert_eq!(
            answer(&output),
            json!({"systemMessage": "excuse: the coverage command failed with exit code 3\n\nhow to fix it:\n  excuse explain coverage_command_failed"})
        );
        assert_eq!(output.stderr, "");
        assert_eq!(
            setup.next_turn_context(),
            format!(
                "{ERROR_INTRO}\n\nerror: the coverage command failed with exit code 3\n\nhow to fix it:\n  excuse explain coverage_command_failed\n\nEnd of the output of the coverage command:\nboom"
            )
        );
    }

    #[test]
    fn without_a_limit_the_reason_has_no_count() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        let mut args = CHECK.to_vec();
        args.extend_from_slice(&["--max-blocks", "infinity"]);
        assert_eq!(
            answer(&setup.run(&args))["reason"],
            problems_reason(&setup.cwd(), WAY_OUT_REPEAT)
        );
    }

    #[test]
    fn at_the_limit_the_user_is_told_now_and_the_agent_next_turn() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        let mut args = CHECK.to_vec();
        args.extend_from_slice(&["--max-blocks", "1"]);
        setup.run(&args);
        setup.change_tree();
        let output = setup.run_input(&args, CONTINUED_INPUT);
        assert_eq!(
            answer(&output),
            json!({"systemMessage": "excuse: coverage problems remain after rejecting the changes 1 times; run excuse check to see them"})
        );
        assert_eq!(
            setup.next_turn_context(),
            format!(
                "excuse check still found problems in the coverage of the code after rejecting the changes 1 times. Fix them if they belong to the current work, otherwise report them.\n\n{}",
                check_text(&setup.cwd())
            )
        );
    }

    #[test]
    fn a_limit_of_0_is_accepted() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        let mut args = CHECK.to_vec();
        args.extend_from_slice(&["--max-blocks", "0"]);
        assert_eq!(
            answer(&setup.run(&args)),
            json!({"systemMessage": "excuse: coverage problems remain after rejecting the changes 0 times; run excuse check to see them"})
        );
    }

    #[test]
    fn a_check_without_problems_gives_no_answer() {
        let setup = Setup::repo(&excuse_file(
            COVERAGE,
            &format!("lib/a.ex:2-3 {A_B} a reason\n"),
        ));
        let output = setup.run(&CHECK);
        assert_no_answer(&output);
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn a_send_back_and_a_system_message_are_one_answer() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        fs::create_dir_all(setup.session()).expect("creating the session directory");
        fs::set_permissions(
            setup.tmp.path(&format!("temp/excuse-{}", setup.uid)),
            fs::Permissions::from_mode(0o700),
        )
        .expect("setting the mode");
        let mailbox = format!("{}/mailbox", setup.session());
        mailbox::post(&mailbox, "news").expect("posting a message");
        let locked = Locked::new(&mailbox);
        let value = answer(&setup.run(&CHECK));
        drop(locked);
        assert_eq!(value["decision"], "block");
        let message = value["systemMessage"].as_str().expect("a system message");
        assert!(
            message.starts_with(&format!(
                "excuse: cannot use the state of the hook at ../temp/excuse-{}/claude-code/abc/mailbox\n  caused by: ",
                setup.uid
            )),
            "{message}"
        );
        assert_eq!(value.as_object().expect("an object").len(), 3, "{value}");
    }

    #[test]
    fn invalid_input_is_a_system_message() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        assert_eq!(
            answer(&setup.run_input(&CHECK, r#"{"session_id":"abc"}"#)),
            json!({"systemMessage": "excuse: invalid input from Claude Code\n  caused by: no hook_event_name string\n\nhow to fix it:\n  excuse explain hook_input_invalid"})
        );
    }

    #[test]
    fn values_of_the_limit() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        for value in ["x", "-1", "", "1.5", "Infinity", "inf", "4294967296"] {
            let mut args = CHECK.to_vec();
            args.extend_from_slice(&["--max-blocks", value]);
            assert_argument_error(&setup.run(&args), "--max-blocks");
        }
    }

    #[test]
    fn values_of_the_choices() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        for (option, value) in [
            ("--on-unchanged", "block"),
            ("--on-unchanged", "skip"),
            ("--on-error", "repeat"),
            ("--on-error", "Block"),
        ] {
            let mut args = CHECK.to_vec();
            args.extend_from_slice(&[option, value]);
            assert_argument_error(&setup.run(&args), option);
        }
    }

    #[test]
    fn the_stop_event_is_no_longer_an_argument() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        let output = setup.run(&["hook", "claude-code", "stop"]);
        assert_eq!(output.code, CANNOT_RUN, "{output:?}");
        assert_eq!(output.stdout, "");
    }

    const HANDBACK_INPUT: &str = r#"{"session_id":"abc","agent_id":"a1","hook_event_name":"PreToolUse","tool_name":"SubagentHandback","tool_input":{"message":"FINISHED"}}"#;

    fn gate_args() -> Vec<&'static str> {
        let mut args = CHECK.to_vec();
        args.extend_from_slice(&["--tool", "SubagentHandback"]);
        args
    }

    #[test]
    fn a_tool_call_is_denied_in_the_format_of_pre_tool_use() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        let output = setup.run_input(&gate_args(), HANDBACK_INPUT);
        assert_eq!(
            answer(&output),
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": problems_reason(
                        &setup.cwd(),
                        &format!("You were sent back 1 of 20 times, at most 19 more times. {WAY_OUT_REPEAT}")
                    ),
                }
            })
        );
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn other_events_are_sent_back_in_the_common_format() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        let input = r#"{"session_id":"abc","agent_id":"a1","hook_event_name":"SubagentStop","stop_hook_active":false}"#;
        assert_eq!(
            answer(&setup.run_input(&CHECK, input)),
            json!({
                "decision": "block",
                "reason": problems_reason(
                    &setup.cwd(),
                    &format!("You were sent back 1 of 20 times, at most 19 more times. {WAY_OUT_REPEAT}")
                ),
            })
        );
    }

    #[test]
    fn a_denied_call_and_a_system_message_are_one_answer() {
        let setup = Setup::repo(&excuse_file(
            &format!("rm -rf .git && mkdir .git; {COVERAGE}"),
            "",
        ));
        let value = answer(&setup.run_input(&gate_args(), HANDBACK_INPUT));
        assert_eq!(value["hookSpecificOutput"]["permissionDecision"], "deny");
        let message = value["systemMessage"].as_str().expect("a system message");
        assert!(
            message.starts_with("excuse: git cannot read the working tree"),
            "{message}"
        );
        assert_eq!(value.as_object().expect("an object").len(), 2, "{value}");
    }

    #[test]
    fn a_passing_check_lets_the_call_through() {
        let setup = Setup::repo(&excuse_file(
            COVERAGE,
            &format!("lib/a.ex:2-3 {A_B} a reason\n"),
        ));
        assert_no_answer(&setup.run_input(&gate_args(), HANDBACK_INPUT));
    }

    #[test]
    fn another_tool_gets_no_answer() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        let mut args = CHECK.to_vec();
        args.extend_from_slice(&["--tool", "Bash"]);
        assert_no_answer(&setup.run_input(&args, HANDBACK_INPUT));
    }

    #[test]
    fn the_tool_on_a_stop_input_is_a_system_message() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        assert_eq!(
            answer(&setup.run_input(&gate_args(), STOP_INPUT)),
            json!({"systemMessage": "excuse: invalid input from Claude Code\n  caused by: no tool_name string\n\nhow to fix it:\n  excuse explain hook_input_invalid"})
        );
    }

    #[test]
    fn the_tool_is_given_once() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        let mut args = gate_args();
        args.extend_from_slice(&["--tool", "Bash"]);
        assert_argument_error(&setup.run_input(&args, HANDBACK_INPUT), "--tool");
    }

    const VERIFY: [&str; 3] = ["hook", "claude-code", "verify"];
    const VERIFY_INTRO: &str = "excuse hook claude-code check cannot work in this project, so the coverage of the code will not be checked. Fix it if it belongs to the current work, otherwise report it.";
    const NO_COMMAND: &str = "the excuse file does not configure a coverage command, add coverage_command to its frontmatter\n\nhow to fix it:\n  excuse explain coverage_command_not_configured";
    const SESSION_START: &str = r#"{"session_id":"abc","hook_event_name":"SessionStart"}"#;

    fn without_command() -> String {
        let excuses = excuse_file(COVERAGE, "");
        let line = format!("coverage_command = \"{COVERAGE}\"\n");
        assert!(excuses.contains(&line));
        excuses.replace(&line, "")
    }

    #[test]
    fn verify_gives_no_answer_when_the_hook_can_work() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        let output = setup.run_input(&VERIFY, SESSION_START);
        assert_no_answer(&output);
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn verify_tells_the_agent_and_the_user() {
        let setup = Setup::repo(&without_command());
        assert_eq!(
            answer(&setup.run_input(&VERIFY, SESSION_START)),
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "SessionStart",
                    "additionalContext": format!("{VERIFY_INTRO}\n\nerror: {NO_COMMAND}"),
                },
                "systemMessage": format!("excuse: {NO_COMMAND}"),
            })
        );
    }

    #[test]
    fn verify_names_the_event_of_the_input() {
        let setup = Setup::repo(&without_command());
        let input = r#"{"session_id":"abc","agent_id":"a1","hook_event_name":"SubagentStart"}"#;
        assert_eq!(
            answer(&setup.run_input(&VERIFY, input))["hookSpecificOutput"]["hookEventName"],
            "SubagentStart"
        );
    }

    #[test]
    fn verify_of_an_invalid_input_only_tells_the_user() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        assert_eq!(
            answer(&setup.run_input(&VERIFY, r#"{"session_id":"abc"}"#)),
            json!({"systemMessage": "excuse: invalid input from Claude Code\n  caused by: no hook_event_name string\n\nhow to fix it:\n  excuse explain hook_input_invalid"})
        );
    }

    #[test]
    fn verify_takes_the_excuse_file_option_and_ignores_the_format() {
        let setup = Setup::repo(&without_command());
        setup
            .tmp
            .file("proj/other-excuses.txt", excuse_file(COVERAGE, ""));
        let mut args = VERIFY.to_vec();
        args.extend_from_slice(&["--exfile", "other-excuses.txt", "--format", "json"]);
        assert_no_answer(&setup.run_input(&args, SESSION_START));
    }

    #[test]
    fn verify_writes_warnings_to_stderr() {
        let excuses = excuse_file(COVERAGE, "").replacen("+++\n", "+++\nfoo = 1\n", 1);
        let setup = Setup::repo(&excuses);
        let output = setup.run_input(&VERIFY, SESSION_START);
        assert_no_answer(&output);
        assert_eq!(
            output.stderr,
            "warning: unknown key `foo` in the frontmatter of the excuse file\n"
        );
    }

    #[test]
    fn verify_has_none_of_the_options_of_check() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        for option in [
            &["--tool", "Bash"][..],
            &["--max-blocks", "3"][..],
            &["--on-error", "block"][..],
            &["--on-unchanged", "repeat"][..],
        ] {
            let mut args = VERIFY.to_vec();
            args.extend_from_slice(option);
            assert_argument_error(&setup.run_input(&args, SESSION_START), option[0]);
        }
    }

    #[test]
    fn warnings_go_to_stderr() {
        let excuses = excuse_file(COVERAGE, "").replacen("+++\n", "+++\nfoo = 1\n", 1);
        let setup = Setup::repo(&excuses);
        let output = setup.run(&CHECK);
        assert_eq!(answer(&output)["decision"], "block");
        assert_eq!(
            output.stderr,
            "warning: unknown key `foo` in the frontmatter of the excuse file\n"
        );
    }

    #[test]
    fn the_excuse_file_option_is_given_to_the_check_and_the_format_is_ignored() {
        let setup = Setup::repo(&excuse_file(COVERAGE, ""));
        setup.tmp.file(
            "proj/other-excuses.txt",
            excuse_file(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n")),
        );
        let mut args = CHECK.to_vec();
        args.extend_from_slice(&["--exfile", "other-excuses.txt", "--format", "json"]);
        assert_no_answer(&setup.run(&args));
    }
}

mod explain_command {
    use super::*;
    use crate::explain::{ExplainRequest, explain};
    use crate::explain_text::render_explain;

    fn core(request: ExplainRequest) -> crate::explain::ExplainResponse {
        explain(&request).expect("the core explain")
    }

    #[test]
    fn explains_an_error_in_text() {
        let tmp = TestDir::new();
        let output = excuse(
            &tmp.dir("empty"),
            &["explain", "coverage_command_not_configured"],
        );
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert_eq!(
            output.stdout,
            include_str!("../explain/coverage_command_not_configured.md")
        );
        assert_eq!(
            output.stdout,
            render_explain(&core(ExplainRequest::Name(
                "coverage_command_not_configured".to_string()
            )))
        );
    }

    #[test]
    fn explains_a_problem_in_text() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["explain", "check", "stale"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert_eq!(output.stdout, include_str!("../explain/check/stale.md"));
    }

    #[test]
    fn lists_the_kinds_of_a_command() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["explain", "rm"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stdout, "rm not_found\nrm overlap\n");
    }

    #[test]
    fn lists_everything() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["explain"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert_eq!(output.stdout, render_explain(&core(ExplainRequest::All)));
        assert!(
            output.stdout.starts_with("add_refused\n"),
            "{}",
            output.stdout
        );
        assert!(
            output.stdout.ends_with("rehash past_end_of_file\n"),
            "{}",
            output.stdout
        );
    }

    #[test]
    fn json_output_of_each_shape() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("empty");
        for (args, request) in [
            (&["explain"][..], ExplainRequest::All),
            (
                &["explain", "check"][..],
                ExplainRequest::Name("check".to_string()),
            ),
            (
                &["explain", "report_empty"][..],
                ExplainRequest::Name("report_empty".to_string()),
            ),
            (
                &["explain", "add", "blank"][..],
                ExplainRequest::Problem {
                    command: "add".to_string(),
                    kind: "blank".to_string(),
                },
            ),
        ] {
            let mut json_args = args.to_vec();
            json_args.extend_from_slice(&["--format", "json"]);
            let output = excuse(&cwd, &json_args);
            assert_eq!(output.code, OK, "{args:?}: {}", output.stderr);
            assert_eq!(output.stderr, "", "{args:?}");
            assert_eq!(
                json_line(&output.stdout),
                serde_json::to_value(core(request)).expect("encoding"),
                "{args:?}"
            );
        }
        let output = excuse(&cwd, &["--format=json", "explain", "report_empty"]);
        assert_eq!(
            json_line(&output.stdout),
            json!({
                "status": "ok",
                "code": "report_empty",
                "explanation": include_str!("../explain/report_empty.md").trim_end_matches('\n'),
            })
        );
    }

    #[test]
    fn works_without_an_excuse_file() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["explain", "excuse_file_not_found"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn works_with_a_broken_excuse_file() {
        let tmp = TestDir::new();
        tmp.file("proj/test-excuses.txt", "no frontmatter\nnot an entry\n");
        let output = excuse(&tmp.path("proj"), &["explain", "excuse_file_invalid"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
        assert_eq!(
            output.stdout,
            include_str!("../explain/excuse_file_invalid.md")
        );
    }

    #[test]
    fn the_exfile_option_is_ignored() {
        let tmp = TestDir::new();
        let cwd = tmp.dir("empty");
        for args in [
            &["explain", "-f", "nope.txt", "check", "stale"][..],
            &["--exfile", "nope.txt", "explain", "check", "stale"][..],
        ] {
            let output = excuse(&cwd, args);
            assert_eq!(output.code, OK, "{args:?}: {}", output.stderr);
            assert_eq!(output.stdout, include_str!("../explain/check/stale.md"));
        }
    }

    #[test]
    fn warnings_of_a_frontmatter_are_not_printed() {
        let tmp = TestDir::new();
        tmp.file(
            "proj/test-excuses.txt",
            "+++\nversion = 2\ncolour = true\n+++\n",
        );
        let output = excuse(&tmp.path("proj"), &["explain", "check", "stale"]);
        assert_eq!(output.code, OK, "{}", output.stderr);
        assert_eq!(output.stderr, "");
    }

    #[test]
    fn unknown_name_in_text() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["explain", "nope"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            output.stderr,
            format!(
                "error: unknown error code or command `nope`, run `excuse explain` for the list\n{}",
                how_to_fix(&["invalid_arguments"])
            )
        );
    }

    #[test]
    fn unknown_problem_in_json() {
        let tmp = TestDir::new();
        let output = excuse(
            &tmp.dir("empty"),
            &["explain", "check", "nope", "--format", "json"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert_eq!(
            json_line(&output.stderr),
            json!({"error": {
                "code": "invalid_arguments",
                "message": "unknown problem `check nope`, run `excuse explain` for the list",
                "details": {},
            }})
        );
    }

    #[test]
    fn more_than_two_arguments_is_an_argument_error() {
        let tmp = TestDir::new();
        let output = excuse(&tmp.dir("empty"), &["explain", "check", "stale", "more"]);
        assert_eq!(output.code, CANNOT_RUN);
        assert_eq!(output.stdout, "");
        assert!(!output.stderr.is_empty());
        assert!(
            !output.stderr.contains("excuse explain invalid_arguments"),
            "{}",
            output.stderr
        );
        assert!(
            serde_json::from_str::<Value>(&output.stderr).is_err(),
            "expected text, got {}",
            output.stderr
        );

        let output = excuse(
            &tmp.dir("empty"),
            &["explain", "check", "stale", "more", "--format", "json"],
        );
        assert_eq!(output.code, CANNOT_RUN);
        let value = json_line(&output.stderr);
        assert_eq!(value["error"]["code"], "invalid_arguments");
        assert_eq!(value["error"]["details"], json!({}));
    }

    #[test]
    fn options_of_other_commands_are_argument_errors() {
        let tmp = TestDir::new();
        for args in [
            &["explain", "--all"][..],
            &["explain", "--run-coverage"][..],
            &["explain", "check", "--force"][..],
        ] {
            let output = excuse(&tmp.dir("empty"), args);
            assert_eq!(output.code, CANNOT_RUN, "{args:?}");
            assert_eq!(output.stdout, "", "{args:?}");
        }
    }

    #[test]
    fn help_of_explain() {
        for args in [
            &["explain", "--help"][..],
            &["help", "explain"][..],
            &["explain", "-h"][..],
        ] {
            let tmp = TestDir::new();
            let output = excuse(&tmp.dir("empty"), args);
            assert_eq!(output.code, OK, "args {args:?}");
            assert_eq!(output.stderr, "", "args {args:?}");
            let help = output.stdout;
            assert!(help.contains("Usage:"), "{help}");
            assert!(help.contains("excuse explain"), "{help}");
            assert!(help.contains("[NAME]"), "{help}");
            assert!(help.contains("[KIND]"), "{help}");
        }
    }
}
