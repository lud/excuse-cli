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
            (
                ReportError::UnsupportedFormat {
                    format: "cobertura".to_string(),
                },
                "report_format_unsupported",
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
                    source: LcovError::LineZero { line: 3 },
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
            source: LcovError::LineZero { line: 3 },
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
            Error::from(ReportError::UnsupportedFormat {
                format: "cobertura".to_string(),
            }),
            "report_format_unsupported",
            json!({"format": "cobertura"}),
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
                source: LcovError::InvalidLineRecord { line: 3 },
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
