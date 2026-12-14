use super::*;
use crate::coverage_lcov::LcovError;
use std::error::Error as _;
use std::io;

fn io_error() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "permission denied")
}

fn path() -> String {
    "/proj/some/path".to_string()
}

mod codes {
    use super::*;

    #[test]
    fn discovery_errors() {
        assert_eq!(
            Error::from(DiscoveryError::NotFound { start: path() }).code(),
            "excuse_file_not_found"
        );
        assert_eq!(
            Error::from(DiscoveryError::NotAFile { path: path() }).code(),
            "excuse_file_not_a_file"
        );
        assert_eq!(
            Error::from(DiscoveryError::Unreadable {
                path: path(),
                source: io_error()
            })
            .code(),
            "excuse_file_unreadable"
        );
    }

    #[test]
    fn excuse_file_errors() {
        assert_eq!(
            Error::ExcuseFileMissing { path: path() }.code(),
            "excuse_file_missing"
        );
        assert_eq!(
            Error::ExcuseFileUnreadable {
                path: path(),
                source: io_error()
            }
            .code(),
            "excuse_file_unreadable"
        );
        assert_eq!(
            Error::ExcuseFileInvalid {
                path: path(),
                source: DocumentError::NotUtf8
            }
            .code(),
            "excuse_file_invalid"
        );
    }

    #[test]
    fn report_errors() {
        let cases = [
            (
                ReportError::NotConfigured {
                    missing_format: true,
                    missing_report: true,
                },
                "report_not_configured",
            ),
            (ReportError::NotFound { path: path() }, "report_not_found"),
            (
                ReportError::Unreadable {
                    path: path(),
                    source: io_error(),
                },
                "report_unreadable",
            ),
            (
                ReportError::Invalid {
                    path: path(),
                    source: LcovError::LineZero { line: 3 }.into(),
                },
                "report_invalid",
            ),
            (ReportError::Empty { path: path() }, "report_empty"),
            (
                ReportError::SourceNotFound { path: path() },
                "report_source_not_found",
            ),
            (
                ReportError::SourceUnreadable {
                    path: path(),
                    source: io_error(),
                },
                "report_source_unreadable",
            ),
            (ReportError::LineZero { path: path() }, "report_line_zero"),
        ];
        for (error, code) in cases {
            assert_eq!(Error::from(error).code(), code);
        }
    }

    #[test]
    fn source_errors() {
        assert_eq!(
            Error::from(EntryCheckError::Unreadable {
                path: path(),
                source: io_error()
            })
            .code(),
            "source_unreadable"
        );
    }

    #[test]
    fn codes_are_snake_case() {
        let errors = [
            Error::from(DiscoveryError::NotFound { start: path() }),
            Error::ExcuseFileMissing { path: path() },
            Error::from(ReportError::Empty { path: path() }),
            Error::from(EntryCheckError::Unreadable {
                path: path(),
                source: io_error(),
            }),
        ];
        for error in errors {
            let code = error.code();
            assert!(
                !code.is_empty() && code.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "code {code:?}"
            );
        }
    }
}

mod messages {
    use super::*;

    #[test]
    fn excuse_file_messages_name_the_file() {
        assert_eq!(
            Error::ExcuseFileMissing { path: path() }.to_string(),
            "excuse file /proj/some/path not found"
        );
        assert_eq!(
            Error::ExcuseFileUnreadable {
                path: path(),
                source: io_error()
            }
            .to_string(),
            "cannot read the excuse file /proj/some/path"
        );
        assert_eq!(
            Error::ExcuseFileInvalid {
                path: path(),
                source: DocumentError::NotUtf8
            }
            .to_string(),
            "invalid excuse file /proj/some/path"
        );
    }

    #[test]
    fn wrapped_errors_keep_their_message() {
        let inner = DiscoveryError::NotFound { start: path() };
        let message = inner.to_string();
        assert_eq!(Error::from(inner).to_string(), message);

        let inner = ReportError::NotFound { path: path() };
        let message = inner.to_string();
        assert_eq!(Error::from(inner).to_string(), message);

        let inner = EntryCheckError::Unreadable {
            path: path(),
            source: io_error(),
        };
        let message = inner.to_string();
        assert_eq!(Error::from(inner).to_string(), message);
    }

    #[test]
    fn empty_report_message() {
        assert_eq!(
            Error::from(ReportError::Empty { path: path() }).to_string(),
            "No instrumented line found in the coverage report /proj/some/path"
        );
    }

    #[test]
    fn sources_are_kept_for_the_chain_of_causes() {
        let error = Error::ExcuseFileInvalid {
            path: path(),
            source: DocumentError::NotUtf8,
        };
        let source = error.source().expect("a source");
        assert_eq!(source.to_string(), DocumentError::NotUtf8.to_string());

        let error = Error::ExcuseFileUnreadable {
            path: path(),
            source: io_error(),
        };
        assert_eq!(
            error.source().expect("a source").to_string(),
            "permission denied"
        );

        let error = Error::from(ReportError::Invalid {
            path: path(),
            source: LcovError::LineZero { line: 3 }.into(),
        });
        assert_eq!(
            error.source().expect("a source").to_string(),
            LcovError::LineZero { line: 3 }.to_string()
        );

        assert!(Error::ExcuseFileMissing { path: path() }.source().is_none());
    }
}

mod json {
    use super::*;
    use crate::excuse_document::LineError;
    use crate::excuse_entry::EntryError;
    use crate::excuse_frontmatter::FrontmatterError;
    use serde_json::{Value, json};

    fn encoded(error: Error) -> Value {
        serde_json::to_value(&error).expect("encoding an error")
    }

    fn assert_encoded(error: Error, code: &str, details: Value) {
        let message = error.to_string();
        assert_eq!(
            encoded(error),
            json!({"code": code, "message": message, "details": details})
        );
    }

    #[test]
    fn keys_are_written_in_a_fixed_order() {
        let error = Error::from(ReportError::NotFound {
            path: "/proj/cover/lcov.info".to_string(),
        });
        assert_eq!(
            serde_json::to_string(&error).expect("encoding an error"),
            "{\"code\":\"report_not_found\",\"message\":\"coverage report /proj/cover/lcov.info not found\",\"details\":{\"path\":\"/proj/cover/lcov.info\"}}"
        );
    }

    #[test]
    fn discovery_errors() {
        assert_encoded(
            Error::from(DiscoveryError::NotFound { start: path() }),
            "excuse_file_not_found",
            json!({"start": "/proj/some/path"}),
        );
        assert_encoded(
            Error::from(DiscoveryError::NotAFile { path: path() }),
            "excuse_file_not_a_file",
            json!({"path": "/proj/some/path"}),
        );
        assert_encoded(
            Error::from(DiscoveryError::Unreadable {
                path: path(),
                source: io_error(),
            }),
            "excuse_file_unreadable",
            json!({"path": "/proj/some/path", "cause": "permission denied"}),
        );
    }

    #[test]
    fn excuse_file_missing_and_unreadable() {
        assert_encoded(
            Error::ExcuseFileMissing { path: path() },
            "excuse_file_missing",
            json!({"path": "/proj/some/path"}),
        );
        assert_encoded(
            Error::ExcuseFileUnreadable {
                path: path(),
                source: io_error(),
            },
            "excuse_file_unreadable",
            json!({"path": "/proj/some/path", "cause": "permission denied"}),
        );
    }

    #[test]
    fn invalid_excuse_file_lists_its_invalid_lines() {
        assert_encoded(
            Error::ExcuseFileInvalid {
                path: path(),
                source: DocumentError::InvalidLines(vec![
                    LineError {
                        line: 6,
                        error: EntryError::MissingHash,
                    },
                    LineError {
                        line: 9,
                        error: EntryError::MissingReason,
                    },
                ]),
            },
            "excuse_file_invalid",
            json!({
                "path": "/proj/some/path",
                "cause": "the excuse file has 2 invalid lines",
                "lines": [
                    {"line": 6, "message": "missing hash"},
                    {"line": 9, "message": "missing reason"},
                ],
            }),
        );
    }

    #[test]
    fn invalid_excuse_file_without_line_errors_has_an_empty_list() {
        assert_encoded(
            Error::ExcuseFileInvalid {
                path: path(),
                source: DocumentError::NotUtf8,
            },
            "excuse_file_invalid",
            json!({
                "path": "/proj/some/path",
                "cause": "the excuse file is not valid UTF-8",
                "lines": [],
            }),
        );
        assert_encoded(
            Error::ExcuseFileInvalid {
                path: path(),
                source: DocumentError::Frontmatter(FrontmatterError::MissingVersion),
            },
            "excuse_file_invalid",
            json!({
                "path": "/proj/some/path",
                "cause": "the frontmatter has no `version`",
                "lines": [],
            }),
        );
    }

    #[test]
    fn report_errors() {
        assert_encoded(
            Error::from(ReportError::NotConfigured {
                missing_format: true,
                missing_report: false,
            }),
            "report_not_configured",
            json!({"missing_format": true, "missing_report": false}),
        );
        assert_encoded(
            Error::from(ReportError::NotFound { path: path() }),
            "report_not_found",
            json!({"path": "/proj/some/path"}),
        );
        assert_encoded(
            Error::from(ReportError::Unreadable {
                path: path(),
                source: io_error(),
            }),
            "report_unreadable",
            json!({"path": "/proj/some/path", "cause": "permission denied"}),
        );
        assert_encoded(
            Error::from(ReportError::Invalid {
                path: path(),
                source: LcovError::InvalidLineRecord { line: 3 }.into(),
            }),
            "report_invalid",
            json!({"path": "/proj/some/path", "cause": "line 3: invalid DA record"}),
        );
        assert_encoded(
            Error::from(ReportError::Empty { path: path() }),
            "report_empty",
            json!({"path": "/proj/some/path"}),
        );
        assert_encoded(
            Error::from(ReportError::SourceNotFound { path: path() }),
            "report_source_not_found",
            json!({"path": "/proj/some/path"}),
        );
        assert_encoded(
            Error::from(ReportError::SourceUnreadable {
                path: path(),
                source: io_error(),
            }),
            "report_source_unreadable",
            json!({"path": "/proj/some/path", "cause": "permission denied"}),
        );
        assert_encoded(
            Error::from(ReportError::LineZero { path: path() }),
            "report_line_zero",
            json!({"path": "/proj/some/path"}),
        );
    }

    #[test]
    fn source_errors() {
        assert_encoded(
            Error::from(EntryCheckError::Unreadable {
                path: path(),
                source: io_error(),
            }),
            "source_unreadable",
            json!({"path": "/proj/some/path", "cause": "permission denied"}),
        );
    }

    #[test]
    fn code_and_message_are_those_of_the_error() {
        let error = Error::from(ReportError::Empty { path: path() });
        let (code, message) = (error.code(), error.to_string());
        let value = encoded(error);
        assert_eq!(value["code"], code);
        assert_eq!(value["message"], message);
    }

    #[test]
    fn paths_with_quotes_and_unicode_are_escaped() {
        let odd = "/proj/my \"dir\"/été\t.ex".to_string();
        let text = serde_json::to_string(&Error::ExcuseFileMissing { path: odd.clone() })
            .expect("encoding an error");
        let decoded: Value = serde_json::from_str(&text).expect("decoding the error");
        assert_eq!(decoded["details"]["path"], odd);
    }
}

mod command_line_errors {
    use super::*;
    use serde_json::json;

    fn invalid_arguments() -> Error {
        Error::InvalidArguments {
            message: "unexpected argument '--nope' found".to_string(),
        }
    }

    #[test]
    fn codes() {
        assert_eq!(
            Error::CurrentDirUnavailable.code(),
            "current_dir_unavailable"
        );
        assert_eq!(invalid_arguments().code(), "invalid_arguments");
    }

    #[test]
    fn invalid_arguments_message_is_the_one_it_carries() {
        assert_eq!(
            invalid_arguments().to_string(),
            "unexpected argument '--nope' found"
        );
    }

    #[test]
    fn current_directory_message() {
        assert_eq!(
            Error::CurrentDirUnavailable.to_string(),
            "cannot use the current directory: it is unavailable or not valid UTF-8"
        );
    }

    #[test]
    fn json_has_empty_details() {
        assert_eq!(
            serde_json::to_value(Error::CurrentDirUnavailable).expect("encoding an error"),
            json!({
                "code": "current_dir_unavailable",
                "message": "cannot use the current directory: it is unavailable or not valid UTF-8",
                "details": {},
            })
        );
        assert_eq!(
            serde_json::to_value(invalid_arguments()).expect("encoding an error"),
            json!({
                "code": "invalid_arguments",
                "message": "unexpected argument '--nope' found",
                "details": {},
            })
        );
    }

    #[test]
    fn neither_has_a_cause() {
        assert!(Error::CurrentDirUnavailable.source().is_none());
        assert!(invalid_arguments().source().is_none());
    }
}

mod add_errors {
    use super::*;
    use crate::add::{AddProblem, AddProblemKind};
    use serde_json::json;

    fn problem(kind: AddProblemKind) -> AddProblem {
        AddProblem {
            range: "/proj/lib/a.ex:3".to_string(),
            path: "/proj/lib/a.ex".to_string(),
            start: 3,
            end: 3,
            kind,
        }
    }

    fn refused(problems: Vec<AddProblem>) -> Error {
        Error::AddRefused {
            path: "/proj/test-excuses.txt".to_string(),
            problems,
        }
    }

    fn unwritable() -> Error {
        Error::ExcuseFileUnwritable {
            path: "/proj/test-excuses.txt".to_string(),
            source: io_error(),
        }
    }

    #[test]
    fn codes() {
        assert_eq!(refused(vec![]).code(), "add_refused");
        assert_eq!(unwritable().code(), "excuse_file_unwritable");
    }

    #[test]
    fn refusal_message_counts_the_problems() {
        assert_eq!(
            refused(vec![problem(AddProblemKind::Blank)]).to_string(),
            "cannot add to the excuse file /proj/test-excuses.txt: the request has 1 problem"
        );
        assert_eq!(
            refused(vec![
                problem(AddProblemKind::Blank),
                problem(AddProblemKind::MissingFile)
            ])
            .to_string(),
            "cannot add to the excuse file /proj/test-excuses.txt: the request has 2 problems"
        );
    }

    #[test]
    fn unwritable_message_names_the_file_and_keeps_its_cause() {
        let error = unwritable();
        assert_eq!(
            error.to_string(),
            "cannot write the excuse file /proj/test-excuses.txt"
        );
        assert_eq!(
            error.source().expect("a source").to_string(),
            "permission denied"
        );
    }

    #[test]
    fn refusal_has_no_source() {
        assert!(
            refused(vec![problem(AddProblemKind::Blank)])
                .source()
                .is_none()
        );
    }

    #[test]
    fn refusal_json_lists_every_problem() {
        let error = refused(vec![
            problem(AddProblemKind::Covered { covered: vec![3] }),
            problem(AddProblemKind::NotAFile),
        ]);
        let message = error.to_string();
        assert_eq!(
            serde_json::to_value(&error).expect("encoding an error"),
            json!({
                "code": "add_refused",
                "message": message,
                "details": {
                    "path": "/proj/test-excuses.txt",
                    "problems": [
                        {"kind": "covered", "range": "/proj/lib/a.ex:3", "path": "/proj/lib/a.ex",
                         "start": 3, "end": 3, "covered": [3]},
                        {"kind": "not_a_file", "range": "/proj/lib/a.ex:3", "path": "/proj/lib/a.ex",
                         "start": 3, "end": 3},
                    ],
                },
            })
        );
    }

    #[test]
    fn keys_of_a_refusal_are_written_in_a_fixed_order() {
        assert_eq!(
            serde_json::to_string(&refused(vec![problem(AddProblemKind::Blank)]))
                .expect("encoding an error"),
            "{\"code\":\"add_refused\",\"message\":\"cannot add to the excuse file /proj/test-excuses.txt: the request has 1 problem\",\"details\":{\"path\":\"/proj/test-excuses.txt\",\"problems\":[{\"kind\":\"blank\",\"range\":\"/proj/lib/a.ex:3\",\"path\":\"/proj/lib/a.ex\",\"start\":3,\"end\":3}]}}"
        );
    }

    #[test]
    fn unwritable_json() {
        assert_eq!(
            serde_json::to_value(unwritable()).expect("encoding an error"),
            json!({
                "code": "excuse_file_unwritable",
                "message": "cannot write the excuse file /proj/test-excuses.txt",
                "details": {"path": "/proj/test-excuses.txt", "cause": "permission denied"},
            })
        );
    }
}

mod init_errors {
    use super::*;
    use serde_json::json;

    fn exists() -> Error {
        Error::ExcuseFileExists {
            path: "/proj/test-excuses.txt".to_string(),
        }
    }

    #[test]
    fn code() {
        assert_eq!(exists().code(), "excuse_file_exists");
    }

    #[test]
    fn message() {
        assert_eq!(
            exists().to_string(),
            "excuse file /proj/test-excuses.txt already exists"
        );
        assert!(std::error::Error::source(&exists()).is_none());
    }

    #[test]
    fn json() {
        assert_eq!(
            serde_json::to_value(exists()).expect("encoding"),
            json!({
                "code": "excuse_file_exists",
                "message": "excuse file /proj/test-excuses.txt already exists",
                "details": {"path": "/proj/test-excuses.txt"},
            })
        );
    }
}

mod coverage_command_errors {
    use super::*;
    use serde_json::json;

    const COMMAND: &str = "cd .. && mix coveralls.lcov";

    fn failed(exit_code: Option<i32>, signal: Option<i32>, source: Option<io::Error>) -> Error {
        Error::CoverageCommandFailed {
            command: COMMAND.to_string(),
            exit_code,
            signal,
            source,
            output: None,
        }
    }

    fn failed_with_output(output: &str) -> Error {
        Error::CoverageCommandFailed {
            command: COMMAND.to_string(),
            exit_code: Some(2),
            signal: None,
            source: None,
            output: Some(output.to_string()),
        }
    }

    fn not_updated() -> Error {
        not_updated_with(None)
    }

    fn not_updated_with(output: Option<&str>) -> Error {
        Error::CoverageReportNotUpdated {
            path: "/proj/cover/lcov.info".to_string(),
            output: output.map(str::to_string),
        }
    }

    #[test]
    fn codes() {
        assert_eq!(
            Error::CoverageCommandNotConfigured.code(),
            "coverage_command_not_configured"
        );
        assert_eq!(
            failed(Some(2), None, None).code(),
            "coverage_command_failed"
        );
        assert_eq!(
            failed(None, Some(9), None).code(),
            "coverage_command_failed"
        );
        assert_eq!(
            failed(None, None, Some(io_error())).code(),
            "coverage_command_failed"
        );
        assert_eq!(not_updated().code(), "coverage_report_not_updated");
    }

    #[test]
    fn not_configured_message_says_how_to_fix_it() {
        assert_eq!(
            Error::CoverageCommandNotConfigured.to_string(),
            "the excuse file does not configure a coverage command, add coverage_command to its frontmatter"
        );
    }

    #[test]
    fn failed_message_says_how_the_command_failed() {
        assert_eq!(
            failed(Some(2), None, None).to_string(),
            "the coverage command failed with exit code 2"
        );
        assert_eq!(
            failed(Some(1), None, None).to_string(),
            "the coverage command failed with exit code 1"
        );
        assert_eq!(
            failed(Some(255), None, None).to_string(),
            "the coverage command failed with exit code 255"
        );
        assert_eq!(
            failed(None, Some(9), None).to_string(),
            "the coverage command was killed by signal 9"
        );
        assert_eq!(
            failed(None, None, Some(io_error())).to_string(),
            "cannot start the coverage command"
        );
    }

    #[test]
    fn not_updated_message_names_the_report() {
        assert_eq!(
            not_updated().to_string(),
            "the coverage command did not write the coverage report /proj/cover/lcov.info"
        );
    }

    #[test]
    fn only_a_command_that_cannot_start_has_a_cause() {
        assert_eq!(
            failed(None, None, Some(io_error()))
                .source()
                .expect("a source")
                .to_string(),
            "permission denied"
        );
        assert!(failed(Some(2), None, None).source().is_none());
        assert!(failed(None, Some(9), None).source().is_none());
        assert!(Error::CoverageCommandNotConfigured.source().is_none());
        assert!(not_updated().source().is_none());
    }

    #[test]
    fn not_configured_json_has_empty_details() {
        assert_eq!(
            serde_json::to_value(Error::CoverageCommandNotConfigured).expect("encoding"),
            json!({
                "code": "coverage_command_not_configured",
                "message": "the excuse file does not configure a coverage command, add coverage_command to its frontmatter",
                "details": {},
            })
        );
    }

    #[test]
    fn failed_json_sets_one_of_exit_code_signal_and_cause() {
        assert_eq!(
            serde_json::to_value(failed(Some(2), None, None)).expect("encoding"),
            json!({
                "code": "coverage_command_failed",
                "message": "the coverage command failed with exit code 2",
                "details": {
                    "command": COMMAND,
                    "exit_code": 2,
                    "signal": null,
                    "cause": null,
                    "output": null,
                },
            })
        );
        assert_eq!(
            serde_json::to_value(failed(None, Some(9), None)).expect("encoding"),
            json!({
                "code": "coverage_command_failed",
                "message": "the coverage command was killed by signal 9",
                "details": {
                    "command": COMMAND,
                    "exit_code": null,
                    "signal": 9,
                    "cause": null,
                    "output": null,
                },
            })
        );
        assert_eq!(
            serde_json::to_value(failed(None, None, Some(io_error()))).expect("encoding"),
            json!({
                "code": "coverage_command_failed",
                "message": "cannot start the coverage command",
                "details": {
                    "command": COMMAND,
                    "exit_code": null,
                    "signal": null,
                    "cause": "permission denied",
                    "output": null,
                },
            })
        );
    }

    #[test]
    fn failed_json_carries_the_end_of_the_output() {
        assert_eq!(
            serde_json::to_value(failed_with_output("compiling\n1 test failed")).expect("encoding"),
            json!({
                "code": "coverage_command_failed",
                "message": "the coverage command failed with exit code 2",
                "details": {
                    "command": COMMAND,
                    "exit_code": 2,
                    "signal": null,
                    "cause": null,
                    "output": "compiling\n1 test failed",
                },
            })
        );
    }

    #[test]
    fn keys_of_a_failure_are_written_in_a_fixed_order() {
        assert_eq!(
            serde_json::to_string(&failed(Some(2), None, None)).expect("encoding"),
            r#"{"code":"coverage_command_failed","message":"the coverage command failed with exit code 2","details":{"command":"cd .. && mix coveralls.lcov","exit_code":2,"signal":null,"cause":null,"output":null}}"#
        );
        assert_eq!(
            serde_json::to_string(&not_updated_with(Some("done"))).expect("encoding"),
            r#"{"code":"coverage_report_not_updated","message":"the coverage command did not write the coverage report /proj/cover/lcov.info","details":{"path":"/proj/cover/lcov.info","output":"done"}}"#
        );
    }

    #[test]
    fn output_is_encoded_as_written() {
        let output = "\u{2026} 3 earlier lines left out\nline \"x\" \\ \u{2713}\r\t\0end";
        assert_eq!(
            serde_json::to_value(failed_with_output(output)).expect("encoding")["details"]["output"],
            json!(output)
        );
    }

    #[test]
    fn the_output_is_no_cause() {
        assert!(failed_with_output("compiling").source().is_none());
        assert!(not_updated_with(Some("done")).source().is_none());
    }

    #[test]
    fn command_is_encoded_as_written() {
        let error = Error::CoverageCommandFailed {
            command: "mix test\nmix coveralls.lcov \"x\" \\ ✓".to_string(),
            exit_code: Some(1),
            signal: None,
            source: None,
            output: None,
        };
        assert_eq!(
            serde_json::to_value(error).expect("encoding")["details"]["command"],
            json!("mix test\nmix coveralls.lcov \"x\" \\ ✓")
        );
    }

    #[test]
    fn not_updated_json() {
        assert_eq!(
            serde_json::to_value(not_updated()).expect("encoding"),
            json!({
                "code": "coverage_report_not_updated",
                "message": "the coverage command did not write the coverage report /proj/cover/lcov.info",
                "details": {"path": "/proj/cover/lcov.info", "output": null},
            })
        );
        assert_eq!(
            serde_json::to_value(not_updated_with(Some("coverage written elsewhere")))
                .expect("encoding"),
            json!({
                "code": "coverage_report_not_updated",
                "message": "the coverage command did not write the coverage report /proj/cover/lcov.info",
                "details": {"path": "/proj/cover/lcov.info", "output": "coverage written elsewhere"},
            })
        );
    }
}

mod hook_errors {
    use super::*;
    use serde_json::json;

    fn unusable() -> Error {
        Error::HookStateUnusable {
            path: "/tmp/excuse-1000/claude-code/abc/mailbox".to_string(),
            source: io_error(),
        }
    }

    #[test]
    fn code() {
        assert_eq!(unusable().code(), "hook_state_unusable");
    }

    #[test]
    fn message_names_the_path_and_keeps_the_cause() {
        assert_eq!(
            unusable().to_string(),
            "cannot use the state of the hook at /tmp/excuse-1000/claude-code/abc/mailbox"
        );
        assert_eq!(
            unusable().source().expect("a source").to_string(),
            "permission denied"
        );
    }

    fn input_invalid() -> Error {
        Error::HookInputInvalid {
            source: crate::claude_code_hook::HookInputError::NoSessionId,
        }
    }

    fn git_failed(exit_code: Option<i32>, stderr: &str) -> Error {
        Error::GitUnavailable {
            source: crate::tree_state::GitError::Failed {
                subcommand: "status".to_string(),
                exit_code,
                stderr: stderr.to_string(),
            },
        }
    }

    #[test]
    fn git_unavailable_code_and_message() {
        let error = git_failed(Some(128), "fatal: not a git repository");
        assert_eq!(error.code(), "git_unavailable");
        assert_eq!(error.to_string(), "git cannot read the working tree");
    }

    #[test]
    fn git_unavailable_causes() {
        use crate::tree_state::GitError;
        let dubious = "fatal: detected dubious ownership in repository at '/srv/repo'\nTo add an exception for this directory, call:\n\n\tgit config --global --add safe.directory /srv/repo";
        for (error, cause) in [
            (
                git_failed(Some(128), "fatal: not a git repository"),
                "git status exited with code 128: fatal: not a git repository".to_string(),
            ),
            (
                git_failed(Some(128), dubious),
                format!("git status exited with code 128: {dubious}"),
            ),
            (
                git_failed(None, "killed"),
                "git status was killed by a signal: killed".to_string(),
            ),
            (
                Error::GitUnavailable {
                    source: GitError::CannotStart(io_error()),
                },
                "permission denied".to_string(),
            ),
        ] {
            assert_eq!(error.source().expect("a source").to_string(), cause);
            assert_eq!(
                serde_json::to_value(&error).expect("encoding"),
                json!({
                    "code": "git_unavailable",
                    "message": "git cannot read the working tree",
                    "details": {"cause": cause},
                })
            );
        }
    }

    #[test]
    fn input_invalid_code() {
        assert_eq!(input_invalid().code(), "hook_input_invalid");
    }

    #[test]
    fn input_invalid_message_keeps_the_cause() {
        assert_eq!(
            input_invalid().to_string(),
            "invalid input from Claude Code"
        );
        assert_eq!(
            input_invalid().source().expect("a source").to_string(),
            "no session_id string"
        );
    }

    #[test]
    fn input_invalid_json_holds_the_cause() {
        assert_eq!(
            serde_json::to_value(input_invalid()).expect("encoding"),
            json!({
                "code": "hook_input_invalid",
                "message": "invalid input from Claude Code",
                "details": {"cause": "no session_id string"},
            })
        );
    }

    #[test]
    fn input_invalid_causes() {
        use crate::claude_code_hook::HookInputError;
        let not_json = serde_json::from_str::<serde_json::Value>("{").expect_err("invalid JSON");
        let not_json_text = not_json.to_string();
        for (cause, text) in [
            (
                HookInputError::Unreadable(io_error()),
                "cannot read the input: permission denied".to_string(),
            ),
            (
                HookInputError::NotJson(not_json),
                format!("not JSON: {not_json_text}"),
            ),
            (
                HookInputError::NoSessionId,
                "no session_id string".to_string(),
            ),
            (
                HookInputError::InvalidSessionId,
                "session_id must be 1 to 128 ASCII letters, digits, - or _".to_string(),
            ),
        ] {
            let error = Error::HookInputInvalid { source: cause };
            assert_eq!(error.source().expect("a source").to_string(), text);
            assert_eq!(
                serde_json::to_value(&error).expect("encoding")["details"],
                json!({"cause": text})
            );
        }
    }

    #[test]
    fn json() {
        assert_eq!(
            serde_json::to_value(unusable()).expect("encoding"),
            json!({
                "code": "hook_state_unusable",
                "message": "cannot use the state of the hook at /tmp/excuse-1000/claude-code/abc/mailbox",
                "details": {
                    "path": "/tmp/excuse-1000/claude-code/abc/mailbox",
                    "cause": "permission denied",
                },
            })
        );
    }
}

mod not_a_git_repository {
    use super::*;
    use serde_json::json;

    #[test]
    fn code_and_message() {
        let error = Error::NotAGitRepository;
        assert_eq!(error.code(), "not_a_git_repository");
        assert_eq!(
            error.to_string(),
            "not in a git repository: excuse hooks check nothing outside one"
        );
        assert!(error.source().is_none());
    }

    #[test]
    fn json_has_empty_details() {
        assert_eq!(
            serde_json::to_value(Error::NotAGitRepository).expect("encoding"),
            json!({
                "code": "not_a_git_repository",
                "message": "not in a git repository: excuse hooks check nothing outside one",
                "details": {},
            })
        );
    }
}
