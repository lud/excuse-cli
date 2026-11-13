use super::*;
use crate::coverage_lcov::LcovError;
use crate::coverage_report::ReportError;
use crate::entry_checks::EntryCheckError;
use crate::excuse_document::{DocumentError, LineError};
use crate::excuse_entry::EntryError;
use crate::excuse_frontmatter::FrontmatterError;
use crate::paths::DiscoveryError;
use std::io;

const CWD: &str = "/home/user/proj";

fn io_error() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "permission denied")
}

fn abs(relative: &str) -> String {
    format!("{CWD}/{relative}")
}

mod single_line_errors {
    use super::*;

    #[test]
    fn error_without_cause_is_one_line() {
        assert_eq!(
            render_error(
                &Error::ExcuseFileMissing {
                    path: abs("custom.txt")
                },
                CWD
            ),
            "error: excuse file custom.txt not found\n"
        );
        assert_eq!(
            render_error(
                &Error::from(ReportError::NotFound {
                    path: abs("cover/lcov.info")
                }),
                CWD
            ),
            "error: coverage report cover/lcov.info not found\n"
        );
    }

    #[test]
    fn error_without_a_path() {
        assert_eq!(
            render_error(
                &Error::from(ReportError::NotConfigured {
                    missing_format: true,
                    missing_report: true
                }),
                CWD
            ),
            "error: the excuse file does not configure a coverage report\n"
        );
        assert_eq!(
            render_error(
                &Error::from(ReportError::UnsupportedFormat {
                    format: "cobertura".to_string()
                }),
                CWD
            ),
            "error: coverage format cobertura is not supported yet\n"
        );
    }

    #[test]
    fn empty_report() {
        assert_eq!(
            render_error(
                &Error::from(ReportError::Empty {
                    path: abs("cover/lcov.info")
                }),
                CWD
            ),
            "error: No instrumented line found in the coverage report cover/lcov.info\n"
        );
    }

    #[test]
    fn files_listed_by_the_report() {
        assert_eq!(
            render_error(
                &Error::from(ReportError::SourceNotFound {
                    path: abs("lib/gone.ex")
                }),
                CWD
            ),
            "error: the coverage report lists lib/gone.ex, which is not a file\n"
        );
        assert_eq!(
            render_error(
                &Error::from(ReportError::LineZero {
                    path: abs("lib/a.ex")
                }),
                CWD
            ),
            "error: the coverage report lists line 0 of lib/a.ex\n"
        );
    }

    #[test]
    fn excuse_file_that_is_not_a_file() {
        assert_eq!(
            render_error(
                &Error::from(DiscoveryError::NotAFile {
                    path: abs("test-excuses.txt")
                }),
                CWD
            ),
            "error: test-excuses.txt is not a file\n"
        );
    }
}

mod paths {
    use super::*;

    #[test]
    fn path_above_the_current_directory() {
        assert_eq!(
            render_error(
                &Error::from(ReportError::NotFound {
                    path: abs("cover/lcov.info")
                }),
                &abs("lib/deep")
            ),
            "error: coverage report ../../cover/lcov.info not found\n"
        );
    }

    #[test]
    fn path_in_another_tree() {
        assert_eq!(
            render_error(
                &Error::from(ReportError::NotFound {
                    path: "/tmp/build/lcov.info".to_string()
                }),
                CWD
            ),
            "error: coverage report ../../../tmp/build/lcov.info not found\n"
        );
    }

    #[test]
    fn current_directory_itself_is_a_dot() {
        assert_eq!(
            render_error(
                &Error::from(DiscoveryError::NotFound {
                    start: CWD.to_string()
                }),
                CWD
            ),
            "error: no test-excuses.txt found in . or its parent directories\n"
        );
    }

    #[test]
    fn path_with_spaces_and_unicode() {
        assert_eq!(
            render_error(
                &Error::ExcuseFileMissing {
                    path: abs("docs été/my excuses.txt")
                },
                CWD
            ),
            "error: excuse file docs été/my excuses.txt not found\n"
        );
    }

    #[test]
    fn current_directory_at_the_filesystem_root() {
        assert_eq!(
            render_error(
                &Error::ExcuseFileMissing {
                    path: "/custom.txt".to_string()
                },
                "/"
            ),
            "error: excuse file custom.txt not found\n"
        );
    }
}

mod causes {
    use super::*;

    #[test]
    fn io_error_is_printed_as_the_cause() {
        assert_eq!(
            render_error(
                &Error::ExcuseFileUnreadable {
                    path: abs("test-excuses.txt"),
                    source: io_error()
                },
                CWD
            ),
            "error: cannot read the excuse file test-excuses.txt\n  caused by: permission denied\n"
        );
        assert_eq!(
            render_error(
                &Error::from(EntryCheckError::Unreadable {
                    path: abs("lib/a.ex"),
                    source: io_error()
                }),
                CWD
            ),
            "error: cannot read lib/a.ex\n  caused by: permission denied\n"
        );
        assert_eq!(
            render_error(
                &Error::from(DiscoveryError::Unreadable {
                    path: abs("test-excuses.txt"),
                    source: io_error()
                }),
                &abs("lib")
            ),
            "error: cannot look for ../test-excuses.txt\n  caused by: permission denied\n"
        );
    }

    #[test]
    fn report_errors_with_a_cause() {
        assert_eq!(
            render_error(
                &Error::from(ReportError::Unreadable {
                    path: abs("cover/lcov.info"),
                    source: io_error()
                }),
                CWD
            ),
            "error: cannot read the coverage report cover/lcov.info\n  caused by: permission denied\n"
        );
        assert_eq!(
            render_error(
                &Error::from(ReportError::Invalid {
                    path: abs("cover/lcov.info"),
                    source: LcovError::InvalidLineRecord { line: 3 }
                }),
                CWD
            ),
            "error: invalid coverage report cover/lcov.info\n  caused by: line 3: invalid DA record\n"
        );
        assert_eq!(
            render_error(
                &Error::from(ReportError::SourceUnreadable {
                    path: abs("lib/a.ex"),
                    source: io_error()
                }),
                CWD
            ),
            "error: cannot look at lib/a.ex, listed in the coverage report\n  caused by: permission denied\n"
        );
    }

    #[test]
    fn invalid_excuse_file_for_its_encoding_or_its_frontmatter() {
        assert_eq!(
            render_error(
                &Error::ExcuseFileInvalid {
                    path: abs("test-excuses.txt"),
                    source: DocumentError::NotUtf8
                },
                CWD
            ),
            "error: invalid excuse file test-excuses.txt\n  caused by: the excuse file is not valid UTF-8\n"
        );
        assert_eq!(
            render_error(
                &Error::ExcuseFileInvalid {
                    path: abs("test-excuses.txt"),
                    source: DocumentError::Frontmatter(FrontmatterError::MissingVersion)
                },
                CWD
            ),
            "error: invalid excuse file test-excuses.txt\n  caused by: the frontmatter has no `version`\n"
        );
    }

    #[test]
    fn invalid_excuse_file_lists_every_invalid_line() {
        let error = Error::ExcuseFileInvalid {
            path: abs("test-excuses.txt"),
            source: DocumentError::InvalidLines(vec![
                LineError {
                    line: 6,
                    error: EntryError::MissingHash,
                },
                LineError {
                    line: 9,
                    error: EntryError::MissingReason,
                },
                LineError {
                    line: 120,
                    error: EntryError::InvalidHash("nothash".to_string()),
                },
            ]),
        };
        assert_eq!(
            render_error(&error, &abs("lib")),
            "error: invalid excuse file ../test-excuses.txt\n\
             \x20 caused by: the excuse file has 3 invalid lines\n\
             \x20 line 6: missing hash\n\
             \x20 line 9: missing reason\n\
             \x20 line 120: invalid hash: \"nothash\"\n"
        );
    }

    #[test]
    fn many_invalid_lines_are_all_printed() {
        let lines: Vec<LineError> = (1..=500)
            .map(|line| LineError {
                line,
                error: EntryError::MissingHash,
            })
            .collect();
        let error = Error::ExcuseFileInvalid {
            path: abs("test-excuses.txt"),
            source: DocumentError::InvalidLines(lines),
        };
        let text = render_error(&error, CWD);
        assert_eq!(text.lines().count(), 502);
        assert!(text.ends_with("  line 500: missing hash\n"), "{text}");
    }

    #[test]
    fn text_ends_with_a_single_newline() {
        let errors = [
            Error::ExcuseFileMissing {
                path: abs("custom.txt"),
            },
            Error::ExcuseFileUnreadable {
                path: abs("test-excuses.txt"),
                source: io_error(),
            },
        ];
        for error in errors {
            let text = render_error(&error, CWD);
            assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
        }
    }
}

mod review_additions {
    use super::*;

    #[test]
    fn command_line_errors_have_no_path() {
        assert_eq!(
            render_error(&Error::CurrentDirUnavailable, ""),
            "error: cannot use the current directory: it is unavailable or not valid UTF-8\n"
        );
        assert_eq!(
            render_error(
                &Error::InvalidArguments {
                    message: "unexpected argument '/home/user/proj' found".to_string()
                },
                CWD
            ),
            "error: unexpected argument '/home/user/proj' found\n"
        );
    }
    use std::fmt;

    #[derive(Debug)]
    struct Inner;

    impl fmt::Display for Inner {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "the disk is gone")
        }
    }

    impl std::error::Error for Inner {}

    #[derive(Debug)]
    struct Outer;

    impl fmt::Display for Outer {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "the read was interrupted")
        }
    }

    impl std::error::Error for Outer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&Inner)
        }
    }

    #[test]
    fn every_cause_of_the_chain_is_printed() {
        let error = Error::ExcuseFileUnreadable {
            path: abs("test-excuses.txt"),
            source: io::Error::other(Outer),
        };
        assert_eq!(
            render_error(&error, CWD),
            "error: cannot read the excuse file test-excuses.txt\n\
             \x20 caused by: the read was interrupted\n\
             \x20 caused by: the disk is gone\n"
        );
    }
}
