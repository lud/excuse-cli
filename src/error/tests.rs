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
