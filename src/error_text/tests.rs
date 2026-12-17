use super::*;
use crate::coverage_lcov::LcovError;
use crate::coverage_report::ReportError;
use crate::entry_checks::EntryCheckError;
use crate::excuse_document::{DocumentError, LineError};
use crate::excuse_entry::EntryError;
use crate::excuse_frontmatter::FrontmatterError;
use crate::excuse_parser::ParseError;
use crate::paths::DiscoveryError;
use std::io;

const CWD: &str = "/home/user/proj";

fn io_error() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "permission denied")
}

fn abs(relative: &str) -> String {
    format!("{CWD}/{relative}")
}

// The text of an error without its pointers to `excuse explain`, whose form is checked here and
// whose content is checked in the `pointers` module.
fn render(error: &Error, cwd: &str) -> String {
    without_pointers(&render_error(error, cwd))
}

fn without_pointers(text: &str) -> String {
    let (before, after) = text
        .rsplit_once("\nhow to fix ")
        .unwrap_or_else(|| panic!("no pointer to excuse explain: {text:?}"));
    assert!(
        before.ends_with('\n'),
        "no blank line before the pointers: {text:?}"
    );
    let (heading, mut rest) = after
        .split_once(":\n")
        .unwrap_or_else(|| panic!("no heading: {text:?}"));
    let mut commands = 0;
    while let Some(line_rest) = rest.strip_prefix("  excuse explain ") {
        let (_, next) = line_rest
            .split_once('\n')
            .unwrap_or_else(|| panic!("no newline after a pointer: {text:?}"));
        rest = next;
        commands += 1;
    }
    assert!(commands > 0, "no command after the heading: {text:?}");
    let expected = if commands == 1 { "it" } else { "them" };
    assert_eq!(heading, expected, "{text:?}");
    format!("{before}{rest}")
}

mod single_line_errors {
    use super::*;

    #[test]
    fn error_without_cause_is_one_line() {
        assert_eq!(
            render(
                &Error::ExcuseFileMissing {
                    path: abs("custom.txt")
                },
                CWD
            ),
            "error: excuse file custom.txt not found\n"
        );
        assert_eq!(
            render(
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
            render(
                &Error::from(ReportError::NotConfigured {
                    missing_format: true,
                    missing_report: true
                }),
                CWD
            ),
            "error: the excuse file does not configure a coverage report\n"
        );
    }

    #[test]
    fn empty_report() {
        assert_eq!(
            render(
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
            render(
                &Error::from(ReportError::SourceNotFound {
                    path: abs("lib/gone.ex")
                }),
                CWD
            ),
            "error: the coverage report lists lib/gone.ex, which is not a file\n"
        );
        assert_eq!(
            render(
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
            render(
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
            render(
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
            render(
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
            render(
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
            render(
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
            render(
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
            render(
                &Error::ExcuseFileUnreadable {
                    path: abs("test-excuses.txt"),
                    source: io_error()
                },
                CWD
            ),
            "error: cannot read the excuse file test-excuses.txt\n  caused by: permission denied\n"
        );
        assert_eq!(
            render(
                &Error::from(EntryCheckError::Unreadable {
                    path: abs("lib/a.ex"),
                    source: io_error()
                }),
                CWD
            ),
            "error: cannot read lib/a.ex\n  caused by: permission denied\n"
        );
        assert_eq!(
            render(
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
            render(
                &Error::from(ReportError::Unreadable {
                    path: abs("cover/lcov.info"),
                    source: io_error()
                }),
                CWD
            ),
            "error: cannot read the coverage report cover/lcov.info\n  caused by: permission denied\n"
        );
        assert_eq!(
            render(
                &Error::from(ReportError::Invalid {
                    path: abs("cover/lcov.info"),
                    source: LcovError::InvalidLineRecord { line: 3 }.into()
                }),
                CWD
            ),
            "error: invalid coverage report cover/lcov.info\n  caused by: line 3: invalid DA record\n"
        );
        assert_eq!(
            render(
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
            render(
                &Error::ExcuseFileInvalid {
                    path: abs("test-excuses.txt"),
                    source: DocumentError::NotUtf8
                },
                CWD
            ),
            "error: invalid excuse file test-excuses.txt\n  caused by: the excuse file is not valid UTF-8\n"
        );
        assert_eq!(
            render(
                &Error::ExcuseFileInvalid {
                    path: abs("test-excuses.txt"),
                    source: DocumentError::Frontmatter(FrontmatterError::MissingVersion)
                },
                CWD
            ),
            "error: invalid excuse file test-excuses.txt\n  caused by: the frontmatter has no `version`\n"
        );
        assert_eq!(
            render(
                &Error::ExcuseFileInvalid {
                    path: abs("test-excuses.txt"),
                    source: DocumentError::Frontmatter(FrontmatterError::UnknownFormat(
                        "cobertura".to_string()
                    ))
                },
                CWD
            ),
            "error: invalid excuse file test-excuses.txt\n  caused by: unknown coverage format \"cobertura\" in the frontmatter, supported formats: lcov\n"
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
            render(&error, &abs("lib")),
            "error: invalid excuse file ../test-excuses.txt\n\
             \x20 caused by: the excuse file has 3 invalid lines\n\
             \x20 line 6: missing hash\n\
             \x20 line 9: missing reason\n\
             \x20 line 120: invalid hash: \"nothash\"\n"
        );
    }

    #[test]
    fn invalid_ranges_of_the_excuse_file_name_the_problem() {
        let invalid_range = |line, error| LineError {
            line,
            error: EntryError::InvalidRange(error),
        };
        let error = Error::ExcuseFileInvalid {
            path: abs("test-excuses.txt"),
            source: DocumentError::InvalidLines(vec![
                invalid_range(6, ParseError::Malformed("lib/a.ex".to_string())),
                invalid_range(7, ParseError::EndBeforeStart("lib/a.ex:5-2".to_string())),
                invalid_range(8, ParseError::InvalidLineNo("lib/a.ex:0".to_string())),
            ]),
        };
        assert_eq!(
            render(&error, CWD),
            "error: invalid excuse file test-excuses.txt\n\
             \x20 caused by: the excuse file has 3 invalid lines\n\
             \x20 line 6: invalid range: expected `path:line` or `path:start-end`\n\
             \x20 line 7: invalid range: the end is before the start\n\
             \x20 line 8: invalid range: invalid line number\n"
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
        let text = render(&error, CWD);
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
            let text = render(&error, CWD);
            assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
        }
    }
}

mod review_additions {
    use super::*;

    #[test]
    fn command_line_errors_have_no_path() {
        assert_eq!(
            render(&Error::CurrentDirUnavailable, ""),
            "error: cannot use the current directory: it is unavailable or not valid UTF-8\n"
        );
        assert_eq!(
            render(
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
            render(&error, CWD),
            "error: cannot read the excuse file test-excuses.txt\n\
             \x20 caused by: the read was interrupted\n\
             \x20 caused by: the disk is gone\n"
        );
    }
}

mod add_errors {
    use super::*;
    use crate::add::{AddProblem, AddProblemKind, OtherRange};
    use crate::check::OtherEntry;

    // A problem as the core builds it: the range of an absolute path, written
    // as `range` text too.
    fn problem(range: &str, path: &str, lines: (u32, u32), kind: AddProblemKind) -> AddProblem {
        AddProblem {
            range: range.to_string(),
            path: path.to_string(),
            start: lines.0,
            end: lines.1,
            kind,
        }
    }

    fn in_proj(relative: &str, lines: (u32, u32), kind: AddProblemKind) -> AddProblem {
        let path = abs(relative);
        let range = if lines.0 == lines.1 {
            format!("{path}:{}", lines.0)
        } else {
            format!("{path}:{}-{}", lines.0, lines.1)
        };
        problem(&range, &path, lines, kind)
    }

    fn refused(problems: Vec<AddProblem>) -> Error {
        Error::AddRefused {
            path: abs("test-excuses.txt"),
            problems,
        }
    }

    fn overlap(line: u32, range: &str) -> AddProblemKind {
        AddProblemKind::Overlap {
            other: OtherEntry {
                line,
                range: range.to_string(),
            },
        }
    }

    fn overlap_in_request(range: &str) -> AddProblemKind {
        AddProblemKind::OverlapInRequest {
            other: OtherRange {
                range: range.to_string(),
            },
        }
    }

    // The lines after the first one, for a refusal rendered from `CWD`.
    fn problem_lines(problems: Vec<AddProblem>) -> String {
        let count = problems.len();
        let text = render(&refused(problems), CWD);
        let noun = if count == 1 { "problem" } else { "problems" };
        let first = format!(
            "error: cannot add to the excuse file test-excuses.txt: the request has {count} {noun}\n"
        );
        match text.strip_prefix(&first) {
            Some(rest) => rest.to_string(),
            None => panic!("unexpected first line:\n{text}"),
        }
    }

    #[test]
    fn unwritable_excuse_file() {
        assert_eq!(
            render(
                &Error::ExcuseFileUnwritable {
                    path: abs("test-excuses.txt"),
                    source: io_error()
                },
                CWD
            ),
            "error: cannot write the excuse file test-excuses.txt\n  caused by: permission denied\n"
        );
        assert_eq!(
            render(
                &Error::ExcuseFileUnwritable {
                    path: abs("test-excuses.txt"),
                    source: io_error()
                },
                &abs("lib/deep")
            ),
            "error: cannot write the excuse file ../../test-excuses.txt\n  caused by: permission denied\n"
        );
    }

    #[test]
    fn refusal_from_the_spec() {
        let error = refused(vec![
            in_proj(
                "lib/a.ex",
                (3, 3),
                AddProblemKind::Covered { covered: vec![3] },
            ),
            in_proj("lib/a.ex", (10, 12), overlap(15, &abs("lib/a.ex:12"))),
        ]);
        assert_eq!(
            render(&error, CWD),
            "error: cannot add to the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/a.ex:3: covered lines: 3\n\
             \x20 lib/a.ex:10-12: overlaps the entry lib/a.ex:12 at line 15\n"
        );
    }

    #[test]
    fn a_single_problem() {
        assert_eq!(
            render(
                &refused(vec![in_proj("lib/a.ex", (3, 3), AddProblemKind::Blank)]),
                CWD
            ),
            "error: cannot add to the excuse file test-excuses.txt: the request has 1 problem\n\
             \x20 lib/a.ex:3: only blank lines\n"
        );
    }

    #[test]
    fn text_of_each_kind() {
        assert_eq!(
            problem_lines(vec![
                problem(
                    "/home/user/other/a.ex:3",
                    "/home/user/other/a.ex",
                    (3, 3),
                    AddProblemKind::OutsideRoot
                ),
                in_proj("lib", (1, 1), AddProblemKind::NotAFile),
                in_proj("lib/gone.ex", (2, 4), AddProblemKind::MissingFile),
                in_proj(
                    "lib/a.ex",
                    (40, 50),
                    AddProblemKind::PastEndOfFile { file_lines: 4 }
                ),
                in_proj("lib/a.ex", (5, 5), AddProblemKind::Blank),
                in_proj(
                    "lib/a.ex",
                    (1, 9),
                    AddProblemKind::Covered {
                        covered: vec![1, 3, 5, 6, 7, 9]
                    }
                ),
                in_proj("lib/a.ex", (7, 7), AddProblemKind::NothingToExcuse),
                in_proj("lib/a.ex", (10, 12), overlap(15, &abs("lib/a.ex:12"))),
                in_proj(
                    "lib/a.ex",
                    (20, 22),
                    overlap_in_request(&abs("lib/a.ex:21"))
                ),
            ]),
            "  ../other/a.ex:3: outside the directory of the excuse file\n\
             \x20 lib:1: not a file\n\
             \x20 lib/gone.ex:2-4: no such file\n\
             \x20 lib/a.ex:40-50: past the end of the file, which has 4 lines\n\
             \x20 lib/a.ex:5: only blank lines\n\
             \x20 lib/a.ex:1-9: covered lines: 1, 3, 5-7, 9\n\
             \x20 lib/a.ex:7: no uncovered line to excuse\n\
             \x20 lib/a.ex:10-12: overlaps the entry lib/a.ex:12 at line 15\n\
             \x20 lib/a.ex:20-22: overlaps lib/a.ex:21, also in the request\n"
        );
    }

    #[test]
    fn file_line_counts() {
        assert_eq!(
            problem_lines(vec![
                in_proj(
                    "lib/a.ex",
                    (2, 2),
                    AddProblemKind::PastEndOfFile { file_lines: 1 }
                ),
                in_proj(
                    "lib/empty.ex",
                    (1, 1),
                    AddProblemKind::PastEndOfFile { file_lines: 0 }
                ),
            ]),
            "  lib/a.ex:2: past the end of the file, which has 1 line\n\
             \x20 lib/empty.ex:1: past the end of the file, which has 0 lines\n"
        );
    }

    #[test]
    fn covered_lines() {
        assert_eq!(
            problem_lines(vec![
                in_proj(
                    "lib/a.ex",
                    (1, 4),
                    AddProblemKind::Covered {
                        covered: vec![1, 2, 3, 4]
                    }
                ),
                in_proj(
                    "lib/a.ex",
                    (10, 14),
                    AddProblemKind::Covered {
                        covered: vec![10, 12, 14]
                    }
                ),
                in_proj(
                    "lib/big.ex",
                    (4294967294, 4294967295),
                    AddProblemKind::Covered {
                        covered: vec![4294967294, 4294967295]
                    }
                ),
            ]),
            "  lib/a.ex:1-4: covered lines: 1-4\n\
             \x20 lib/a.ex:10-14: covered lines: 10, 12, 14\n\
             \x20 lib/big.ex:4294967294-4294967295: covered lines: 4294967294-4294967295\n"
        );
    }

    #[test]
    fn every_problem_is_printed_in_order() {
        let problems: Vec<AddProblem> = (1..=200)
            .rev()
            .map(|line| in_proj("lib/a.ex", (line, line), AddProblemKind::Blank))
            .collect();
        let text = render(&refused(problems), CWD);
        assert_eq!(text.lines().count(), 201);
        assert!(
            text.starts_with(
                "error: cannot add to the excuse file test-excuses.txt: the request has 200 problems\n  lib/a.ex:200: only blank lines\n"
            ),
            "{text}"
        );
        assert!(text.ends_with("  lib/a.ex:1: only blank lines\n"), "{text}");
        assert!(!text.contains("other problem"), "{text}");
    }

    #[test]
    fn paths_relative_to_a_subdirectory() {
        let error = refused(vec![
            in_proj("lib/a.ex", (3, 3), AddProblemKind::NothingToExcuse),
            in_proj("lib/a.ex", (10, 12), overlap(15, &abs("lib/b.ex:12"))),
            in_proj("doc/a.ex", (1, 2), overlap_in_request(&abs("lib/a.ex:2"))),
        ]);
        assert_eq!(
            render(&error, &abs("lib")),
            "error: cannot add to the excuse file ../test-excuses.txt: the request has 3 problems\n\
             \x20 a.ex:3: no uncovered line to excuse\n\
             \x20 a.ex:10-12: overlaps the entry b.ex:12 at line 15\n\
             \x20 ../doc/a.ex:1-2: overlaps a.ex:2, also in the request\n"
        );
    }

    #[test]
    fn quotes_follow_the_relative_path() {
        // Only the directory of the excuse file needs quotes: the relative
        // ranges are written without them, and a path with a space inside the
        // project gets them.
        let cwd = "/home/user/my proj";
        let error = Error::AddRefused {
            path: format!("{cwd}/test-excuses.txt"),
            problems: vec![
                problem(
                    "\"/home/user/my proj/lib/a.ex\":3",
                    "/home/user/my proj/lib/a.ex",
                    (3, 3),
                    overlap(6, "\"/home/user/my proj/lib/a.ex\":2-3"),
                ),
                problem(
                    "\"/home/user/my proj/lib/my file.ex\":1",
                    "/home/user/my proj/lib/my file.ex",
                    (1, 1),
                    overlap_in_request("\"/home/user/my proj/lib/c#.ex\":1"),
                ),
            ],
        };
        assert_eq!(
            render(&error, cwd),
            "error: cannot add to the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/a.ex:3: overlaps the entry lib/a.ex:2-3 at line 6\n\
             \x20 \"lib/my file.ex\":1: overlaps \"lib/c#.ex\":1, also in the request\n"
        );
    }

    #[test]
    fn path_with_a_quote_and_a_backslash() {
        let error = refused(vec![problem(
            "\"/home/user/proj/lib/say \\\"hi\\\".ex\":2",
            "/home/user/proj/lib/say \"hi\".ex",
            (2, 2),
            AddProblemKind::MissingFile,
        )]);
        assert_eq!(
            render(&error, CWD),
            "error: cannot add to the excuse file test-excuses.txt: the request has 1 problem\n\
             \x20 \"lib/say \\\"hi\\\".ex\":2: no such file\n"
        );
    }

    #[test]
    fn excuse_file_named_with_the_exfile_option() {
        let error = Error::AddRefused {
            path: abs("config/mes excuses été.txt"),
            problems: vec![in_proj("lib/a.ex", (3, 3), AddProblemKind::Blank)],
        };
        assert_eq!(
            render(&error, CWD),
            "error: cannot add to the excuse file config/mes excuses été.txt: the request has 1 problem\n\
             \x20 lib/a.ex:3: only blank lines\n"
        );
    }
}

mod rm_errors {
    use super::*;
    use crate::check::OtherEntry;
    use crate::rm::RangeNotFound;

    fn range_text(path: &str, (start, end): (u32, u32)) -> String {
        if start == end {
            format!("{path}:{start}")
        } else {
            format!("{path}:{start}-{end}")
        }
    }

    fn not_found(path: &str, lines: (u32, u32)) -> RangeNotFound {
        RangeNotFound::NotFound {
            range: range_text(path, lines),
            path: path.to_string(),
            start: lines.0,
            end: lines.1,
        }
    }

    fn overlap(path: &str, lines: (u32, u32), entries: &[(u32, &str)]) -> RangeNotFound {
        RangeNotFound::Overlap {
            range: range_text(path, lines),
            path: path.to_string(),
            start: lines.0,
            end: lines.1,
            entries: entries
                .iter()
                .map(|(line, range)| OtherEntry {
                    line: *line,
                    range: range.to_string(),
                })
                .collect(),
        }
    }

    fn refused(problems: Vec<RangeNotFound>) -> Error {
        Error::RmRefused {
            path: abs("test-excuses.txt"),
            problems,
        }
    }

    #[test]
    fn refusal_from_the_spec() {
        let error = refused(vec![
            not_found(&abs("lib/b.ex"), (7, 7)),
            overlap(&abs("lib/a.ex"), (2, 2), &[(6, &abs("lib/a.ex:2-3"))]),
        ]);
        assert_eq!(
            render(&error, CWD),
            "error: cannot remove from the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/b.ex:7: no entry at this range\n\
             \x20 lib/a.ex:2: no entry at this range, overlaps the entry lib/a.ex:2-3 at line 6\n"
        );
    }

    #[test]
    fn a_single_problem() {
        assert_eq!(
            render(&refused(vec![not_found(&abs("lib/b.ex"), (7, 9))]), CWD),
            "error: cannot remove from the excuse file test-excuses.txt: the request has 1 problem\n\
             \x20 lib/b.ex:7-9: no entry at this range\n"
        );
    }

    #[test]
    fn overlap_of_several_entries() {
        let error = refused(vec![overlap(
            &abs("lib/a.ex"),
            (2, 5),
            &[
                (6, &abs("lib/a.ex:2-3")),
                (7, &abs("lib/a.ex:5")),
                (12, &abs("lib/a.ex:1-9")),
            ],
        )]);
        assert_eq!(
            render(&error, CWD),
            "error: cannot remove from the excuse file test-excuses.txt: the request has 1 problem\n\
             \x20 lib/a.ex:2-5: no entry at this range, overlaps the entries lib/a.ex:2-3 at line 6, lib/a.ex:5 at line 7, lib/a.ex:1-9 at line 12\n"
        );
    }

    #[test]
    fn paths_relative_to_a_subdirectory() {
        let error = refused(vec![
            not_found(&abs("lib/b.ex"), (7, 7)),
            not_found("/home/user/other/c.ex", (1, 1)),
            overlap(&abs("doc/a.ex"), (2, 2), &[(6, &abs("doc/a.ex:2-3"))]),
        ]);
        assert_eq!(
            render(&error, &abs("lib")),
            "error: cannot remove from the excuse file ../test-excuses.txt: the request has 3 problems\n\
             \x20 b.ex:7: no entry at this range\n\
             \x20 ../../other/c.ex:1: no entry at this range\n\
             \x20 ../doc/a.ex:2: no entry at this range, overlaps the entry ../doc/a.ex:2-3 at line 6\n"
        );
    }

    #[test]
    fn quotes_follow_the_relative_path() {
        let cwd = "/home/user/my proj";
        let error = Error::RmRefused {
            path: format!("{cwd}/test-excuses.txt"),
            problems: vec![
                RangeNotFound::Overlap {
                    range: "\"/home/user/my proj/lib/a.ex\":3".to_string(),
                    path: "/home/user/my proj/lib/a.ex".to_string(),
                    start: 3,
                    end: 3,
                    entries: vec![OtherEntry {
                        line: 6,
                        range: "\"/home/user/my proj/lib/a.ex\":2-3".to_string(),
                    }],
                },
                RangeNotFound::NotFound {
                    range: "\"/home/user/my proj/lib/c#.ex\":1".to_string(),
                    path: "/home/user/my proj/lib/c#.ex".to_string(),
                    start: 1,
                    end: 1,
                },
            ],
        };
        assert_eq!(
            render(&error, cwd),
            "error: cannot remove from the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/a.ex:3: no entry at this range, overlaps the entry lib/a.ex:2-3 at line 6\n\
             \x20 \"lib/c#.ex\":1: no entry at this range\n"
        );
    }

    #[test]
    fn range_with_a_trailing_slash() {
        assert_eq!(
            render(&refused(vec![not_found(&abs("lib/"), (2, 2))]), CWD),
            "error: cannot remove from the excuse file test-excuses.txt: the request has 1 problem\n\
             \x20 lib/:2: no entry at this range\n"
        );
    }

    #[test]
    fn every_problem_is_printed_in_order() {
        let problems: Vec<RangeNotFound> = (1..=200)
            .rev()
            .map(|line| not_found(&abs("lib/a.ex"), (line, line)))
            .collect();
        let text = render(&refused(problems), CWD);
        assert_eq!(text.lines().count(), 201);
        assert!(
            text.starts_with(
                "error: cannot remove from the excuse file test-excuses.txt: the request has 200 problems\n  lib/a.ex:200: no entry at this range\n"
            ),
            "{text}"
        );
        assert!(
            text.ends_with("  lib/a.ex:1: no entry at this range\n"),
            "{text}"
        );
    }
}

mod rehash_errors {
    use super::*;
    use crate::check::{EntryRef, OtherEntry};
    use crate::rehash::{RehashEntryProblem, RehashProblem};
    use crate::rm::RangeNotFound;

    fn range_text(path: &str, (start, end): (u32, u32)) -> String {
        if start == end {
            format!("{path}:{start}")
        } else {
            format!("{path}:{start}-{end}")
        }
    }

    fn not_found(path: &str, lines: (u32, u32)) -> RehashProblem {
        RehashProblem::RangeNotFound(RangeNotFound::NotFound {
            range: range_text(path, lines),
            path: path.to_string(),
            start: lines.0,
            end: lines.1,
        })
    }

    fn overlap(path: &str, lines: (u32, u32), entries: &[(u32, &str)]) -> RehashProblem {
        RehashProblem::RangeNotFound(RangeNotFound::Overlap {
            range: range_text(path, lines),
            path: path.to_string(),
            start: lines.0,
            end: lines.1,
            entries: entries
                .iter()
                .map(|(line, range)| OtherEntry {
                    line: *line,
                    range: range.to_string(),
                })
                .collect(),
        })
    }

    fn entry(line: u32, path: &str, lines: (u32, u32)) -> EntryRef {
        EntryRef {
            line,
            range: range_text(path, lines),
            path: path.to_string(),
            start: lines.0,
            end: lines.1,
            hash: "c60f8ba575c1".to_string(),
            reason: "Debug helper".to_string(),
        }
    }

    fn refused(problems: Vec<RehashProblem>) -> Error {
        Error::RehashRefused {
            path: abs("test-excuses.txt"),
            problems,
        }
    }

    #[test]
    fn refusal_from_the_spec() {
        let error = refused(vec![
            not_found(&abs("lib/b.ex"), (7, 7)),
            RehashProblem::Entry(RehashEntryProblem::PastEndOfFile {
                entry: entry(6, &abs("lib/a.ex"), (2, 9)),
                file_lines: 4,
            }),
        ]);
        assert_eq!(
            render(&error, CWD),
            "error: cannot rehash entries of the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/b.ex:7: no entry at this range\n\
             \x20 lib/a.ex:2-9 at line 6: past the end of the file, which has 4 lines\n"
        );
    }

    #[test]
    fn every_kind_of_problem() {
        let error = refused(vec![
            overlap(
                &abs("lib/a.ex"),
                (2, 5),
                &[(6, &abs("lib/a.ex:2-3")), (7, &abs("lib/a.ex:5"))],
            ),
            overlap(&abs("lib/c.ex"), (1, 1), &[(9, &abs("lib/c.ex:1-2"))]),
            RehashProblem::Entry(RehashEntryProblem::OutsideRoot {
                entry: entry(10, "/home/user/other/a.ex", (1, 1)),
            }),
            RehashProblem::Entry(RehashEntryProblem::NotAFile {
                entry: entry(11, &abs("lib/"), (3, 4)),
            }),
            RehashProblem::Entry(RehashEntryProblem::MissingFile {
                entry: entry(12, &abs("lib/gone.ex"), (5, 5)),
            }),
            RehashProblem::Entry(RehashEntryProblem::PastEndOfFile {
                entry: entry(13, &abs("lib/short.ex"), (2, 2)),
                file_lines: 1,
            }),
            RehashProblem::Entry(RehashEntryProblem::PastEndOfFile {
                entry: entry(14, &abs("lib/empty.ex"), (1, 1)),
                file_lines: 0,
            }),
        ]);
        assert_eq!(
            render(&error, CWD),
            "error: cannot rehash entries of the excuse file test-excuses.txt: the request has 7 problems\n\
             \x20 lib/a.ex:2-5: no entry at this range, overlaps the entries lib/a.ex:2-3 at line 6, lib/a.ex:5 at line 7\n\
             \x20 lib/c.ex:1: no entry at this range, overlaps the entry lib/c.ex:1-2 at line 9\n\
             \x20 ../other/a.ex:1 at line 10: outside the directory of the excuse file\n\
             \x20 lib/:3-4 at line 11: not a file\n\
             \x20 lib/gone.ex:5 at line 12: no such file\n\
             \x20 lib/short.ex:2 at line 13: past the end of the file, which has 1 line\n\
             \x20 lib/empty.ex:1 at line 14: past the end of the file, which has 0 lines\n"
        );
    }

    #[test]
    fn a_single_problem() {
        let error = refused(vec![RehashProblem::Entry(
            RehashEntryProblem::MissingFile {
                entry: entry(6, &abs("lib/gone.ex"), (1, 3)),
            },
        )]);
        assert_eq!(
            render(&error, CWD),
            "error: cannot rehash entries of the excuse file test-excuses.txt: the request has 1 problem\n\
             \x20 lib/gone.ex:1-3 at line 6: no such file\n"
        );
    }

    #[test]
    fn paths_relative_to_a_subdirectory() {
        let error = refused(vec![
            not_found(&abs("lib/b.ex"), (7, 7)),
            RehashProblem::Entry(RehashEntryProblem::MissingFile {
                entry: entry(6, &abs("doc/gone.ex"), (1, 1)),
            }),
            RehashProblem::Entry(RehashEntryProblem::OutsideRoot {
                entry: entry(7, "/home/user/other/c.ex", (2, 2)),
            }),
        ]);
        assert_eq!(
            render(&error, &abs("lib")),
            "error: cannot rehash entries of the excuse file ../test-excuses.txt: the request has 3 problems\n\
             \x20 b.ex:7: no entry at this range\n\
             \x20 ../doc/gone.ex:1 at line 6: no such file\n\
             \x20 ../../other/c.ex:2 at line 7: outside the directory of the excuse file\n"
        );
    }

    #[test]
    fn quotes_follow_the_relative_path() {
        let cwd = "/home/user/my proj";
        let quoted = |path: &str, lines: &str| format!("\"{cwd}/{path}\":{lines}");
        let error = Error::RehashRefused {
            path: format!("{cwd}/test-excuses.txt"),
            problems: vec![
                RehashProblem::Entry(RehashEntryProblem::MissingFile {
                    entry: EntryRef {
                        range: quoted("lib/a.ex", "2-3"),
                        ..entry(6, &format!("{cwd}/lib/a.ex"), (2, 3))
                    },
                }),
                RehashProblem::Entry(RehashEntryProblem::MissingFile {
                    entry: EntryRef {
                        range: quoted("lib/c#.ex", "1"),
                        ..entry(7, &format!("{cwd}/lib/c#.ex"), (1, 1))
                    },
                }),
            ],
        };
        assert_eq!(
            render(&error, cwd),
            "error: cannot rehash entries of the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/a.ex:2-3 at line 6: no such file\n\
             \x20 \"lib/c#.ex\":1 at line 7: no such file\n"
        );
    }

    #[test]
    fn every_problem_is_printed_in_order() {
        let problems: Vec<RehashProblem> = (1..=200)
            .rev()
            .map(|line| {
                RehashProblem::Entry(RehashEntryProblem::MissingFile {
                    entry: entry(line + 5, &abs("lib/a.ex"), (line, line)),
                })
            })
            .collect();
        let text = render(&refused(problems), CWD);
        assert_eq!(text.lines().count(), 201);
        assert!(
            text.starts_with(
                "error: cannot rehash entries of the excuse file test-excuses.txt: the request has 200 problems\n  lib/a.ex:200 at line 205: no such file\n"
            ),
            "{text}"
        );
        assert!(
            text.ends_with("  lib/a.ex:1 at line 6: no such file\n"),
            "{text}"
        );
    }
}

mod init_errors {
    use super::*;

    #[test]
    fn existing_excuse_file() {
        let error = Error::ExcuseFileExists {
            path: abs("test-excuses.txt"),
        };
        assert_eq!(
            render(&error, CWD),
            "error: excuse file test-excuses.txt already exists\n"
        );
        assert_eq!(
            render(&error, &abs("lib/deep")),
            "error: excuse file ../../test-excuses.txt already exists\n"
        );
    }

    #[test]
    fn path_with_spaces() {
        let error = Error::ExcuseFileExists {
            path: abs("my excuses.txt"),
        };
        assert_eq!(
            render(&error, CWD),
            "error: excuse file my excuses.txt already exists\n"
        );
    }
}

mod coverage_command_errors {
    use super::*;

    const TAIL: &str = "End of the output of the coverage command:";

    fn failed(exit_code: Option<i32>, signal: Option<i32>, source: Option<io::Error>) -> Error {
        Error::CoverageCommandFailed {
            command: "mix coveralls.lcov".to_string(),
            exit_code,
            signal,
            source,
            output: None,
        }
    }

    fn failed_with_output(output: &str) -> Error {
        Error::CoverageCommandFailed {
            command: "mix coveralls.lcov".to_string(),
            exit_code: Some(2),
            signal: None,
            source: None,
            output: Some(output.to_string()),
        }
    }

    #[test]
    fn not_configured() {
        assert_eq!(
            render(&Error::CoverageCommandNotConfigured, CWD),
            "error: the excuse file does not configure a coverage command, add coverage_command to its frontmatter\n"
        );
    }

    #[test]
    fn failed_with_an_exit_code_or_a_signal_has_no_cause() {
        assert_eq!(
            render(&failed(Some(3), None, None), CWD),
            "error: the coverage command failed with exit code 3\n"
        );
        assert_eq!(
            render(&failed(None, Some(15), None), CWD),
            "error: the coverage command was killed by signal 15\n"
        );
    }

    #[test]
    fn command_that_cannot_start_prints_its_cause() {
        assert_eq!(
            render(&failed(None, None, Some(io_error())), CWD),
            "error: cannot start the coverage command\n  caused by: permission denied\n"
        );
    }

    #[test]
    fn the_command_is_not_printed() {
        let text = render(&failed(Some(1), None, None), CWD);
        assert!(!text.contains("mix coveralls.lcov"), "{text}");
    }

    #[test]
    fn report_not_updated_is_relative_to_the_current_directory() {
        assert_eq!(
            render(
                &Error::CoverageReportNotUpdated {
                    path: abs("cover/lcov.info"),
                    output: None,
                },
                CWD
            ),
            "error: the coverage command did not write the coverage report cover/lcov.info\n"
        );
        assert_eq!(
            render(
                &Error::CoverageReportNotUpdated {
                    path: "/home/user/cover/lcov.info".to_string(),
                    output: None,
                },
                CWD
            ),
            "error: the coverage command did not write the coverage report ../cover/lcov.info\n"
        );
    }

    #[test]
    fn failed_with_output_ends_with_it() {
        assert_eq!(
            render(&failed_with_output("compiling\n1 test failed"), CWD),
            format!(
                "error: the coverage command failed with exit code 2\n\n{TAIL}\ncompiling\n1 test failed\n"
            )
        );
    }

    #[test]
    fn the_output_comes_after_the_causes() {
        let error = Error::CoverageCommandFailed {
            command: "mix coveralls.lcov".to_string(),
            exit_code: None,
            signal: None,
            source: Some(io_error()),
            output: Some("partial".to_string()),
        };
        assert_eq!(
            render(&error, CWD),
            format!(
                "error: cannot start the coverage command\n  caused by: permission denied\n\n{TAIL}\npartial\n"
            )
        );
    }

    #[test]
    fn the_output_is_written_as_the_error_carries_it() {
        let output = "\u{2026} 3 earlier lines left out\n\nindented\n  10%\r100%";
        assert_eq!(
            render(&failed_with_output(output), CWD),
            format!("error: the coverage command failed with exit code 2\n\n{TAIL}\n{output}\n")
        );
    }

    #[test]
    fn the_paths_inside_the_output_are_left_as_written() {
        let output = format!("{CWD}/cover/lcov.info written");
        assert_eq!(
            render(&failed_with_output(&output), CWD),
            format!("error: the coverage command failed with exit code 2\n\n{TAIL}\n{output}\n")
        );
    }

    #[test]
    fn report_not_updated_with_output_ends_with_it() {
        assert_eq!(
            render(
                &Error::CoverageReportNotUpdated {
                    path: abs("cover/lcov.info"),
                    output: Some(format!("written to {}", abs("cover/lcov.info"))),
                },
                CWD
            ),
            format!(
                "error: the coverage command did not write the coverage report cover/lcov.info\n\n{TAIL}\nwritten to {}\n",
                abs("cover/lcov.info")
            )
        );
    }
}

mod hook_errors {
    use super::*;

    #[test]
    fn state_unusable_names_the_path_relative_to_the_current_directory_and_its_cause() {
        assert_eq!(
            render(
                &Error::HookStateUnusable {
                    path: "/tmp/excuse-1000/claude-code/abc/mailbox".to_string(),
                    source: io_error(),
                },
                CWD
            ),
            "error: cannot use the state of the hook at ../../../tmp/excuse-1000/claude-code/abc/mailbox\n  caused by: permission denied\n"
        );
    }

    #[test]
    fn git_unavailable_gives_its_cause() {
        assert_eq!(
            render(
                &Error::GitUnavailable {
                    source: crate::tree_state::GitError::Failed {
                        subcommand: "rev-parse".to_string(),
                        exit_code: Some(128),
                        stderr: "fatal: not a git repository".to_string(),
                    },
                },
                CWD
            ),
            "error: git cannot read the working tree\n  caused by: git rev-parse exited with code 128: fatal: not a git repository\n"
        );
    }

    #[test]
    fn input_invalid_gives_its_cause() {
        assert_eq!(
            render(
                &Error::HookInputInvalid {
                    source: crate::claude_code_hook::HookInputError::InvalidSessionId,
                },
                CWD
            ),
            "error: invalid input from Claude Code\n  caused by: session_id must be 1 to 128 ASCII letters, digits, - or _\n"
        );
    }
}

mod not_a_git_repository {
    use super::*;

    #[test]
    fn text_has_no_cause() {
        assert_eq!(
            render(&Error::NotAGitRepository, CWD),
            "error: not in a git repository: excuse hooks check nothing outside one\n"
        );
    }
}

mod pointers {
    use super::*;
    use crate::add::{AddProblem, AddProblemKind, OtherRange};
    use crate::check::{EntryRef, OtherEntry};
    use crate::rehash::{RehashEntryProblem, RehashProblem};
    use crate::rm::RangeNotFound;

    fn add_problem(lines: (u32, u32), kind: AddProblemKind) -> AddProblem {
        let path = abs("lib/a.ex");
        AddProblem {
            range: format!("{path}:{}-{}", lines.0, lines.1),
            path,
            start: lines.0,
            end: lines.1,
            kind,
        }
    }

    fn add_overlap(line: u32) -> AddProblemKind {
        AddProblemKind::Overlap {
            other: OtherEntry {
                line,
                range: abs("lib/a.ex:12"),
            },
        }
    }

    fn not_found(start: u32) -> RangeNotFound {
        RangeNotFound::NotFound {
            range: abs(&format!("lib/b.ex:{start}")),
            path: abs("lib/b.ex"),
            start,
            end: start,
        }
    }

    fn rm_overlap(start: u32) -> RangeNotFound {
        RangeNotFound::Overlap {
            range: abs(&format!("lib/a.ex:{start}")),
            path: abs("lib/a.ex"),
            start,
            end: start,
            entries: vec![OtherEntry {
                line: 6,
                range: abs("lib/a.ex:2-3"),
            }],
        }
    }

    fn entry(line: u32) -> EntryRef {
        EntryRef {
            line,
            range: abs("lib/a.ex:2-9"),
            path: abs("lib/a.ex"),
            start: 2,
            end: 9,
            hash: "c60f8ba575c1".to_string(),
            reason: "Debug helper".to_string(),
        }
    }

    #[test]
    fn an_error_points_to_its_code() {
        assert_eq!(
            render_error(&Error::CoverageCommandNotConfigured, CWD),
            "error: the excuse file does not configure a coverage command, add coverage_command to its frontmatter\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain coverage_command_not_configured\n"
        );
        assert_eq!(
            render_error(
                &Error::ExcuseFileMissing {
                    path: abs("custom.txt")
                },
                CWD
            ),
            "error: excuse file custom.txt not found\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain excuse_file_missing\n"
        );
    }

    #[test]
    fn errors_wrapped_from_other_steps_point_to_their_own_code() {
        assert_eq!(
            render_error(
                &Error::from(ReportError::NotConfigured {
                    missing_format: true,
                    missing_report: true
                }),
                CWD
            ),
            "error: the excuse file does not configure a coverage report\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain report_not_configured\n"
        );
        assert_eq!(
            render_error(
                &Error::Discovery(DiscoveryError::NotFound {
                    start: CWD.to_string()
                }),
                CWD
            ),
            "error: no test-excuses.txt found in . or its parent directories\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain excuse_file_not_found\n"
        );
    }

    #[test]
    fn the_pointer_comes_after_the_causes() {
        assert_eq!(
            render_error(
                &Error::ExcuseFileUnwritable {
                    path: abs("test-excuses.txt"),
                    source: io_error()
                },
                CWD
            ),
            "error: cannot write the excuse file test-excuses.txt\n\
             \x20 caused by: permission denied\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain excuse_file_unwritable\n"
        );
    }

    #[test]
    fn the_pointer_comes_after_the_invalid_lines() {
        let error = Error::ExcuseFileInvalid {
            path: abs("test-excuses.txt"),
            source: DocumentError::InvalidLines(vec![LineError {
                line: 6,
                error: EntryError::MissingHash,
            }]),
        };
        let text = render_error(&error, CWD);
        assert!(
            text.ends_with(
                "\x20 line 6: missing hash\n\
                 \n\
                 how to fix it:\n\
                 \x20 excuse explain excuse_file_invalid\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn the_pointer_comes_before_the_output_of_the_coverage_command() {
        let error = Error::CoverageCommandFailed {
            command: "mix coveralls.lcov".to_string(),
            exit_code: Some(2),
            signal: None,
            source: None,
            output: Some("compiling\n1 test failed".to_string()),
        };
        assert_eq!(
            render_error(&error, CWD),
            "error: the coverage command failed with exit code 2\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain coverage_command_failed\n\
             \n\
             End of the output of the coverage command:\n\
             compiling\n\
             1 test failed\n"
        );
        let error = Error::CoverageReportNotUpdated {
            path: abs("cover/lcov.info"),
            output: Some("done".to_string()),
        };
        assert_eq!(
            render_error(&error, CWD),
            "error: the coverage command did not write the coverage report cover/lcov.info\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain coverage_report_not_updated\n\
             \n\
             End of the output of the coverage command:\n\
             done\n"
        );
    }

    #[test]
    fn errors_of_the_hook() {
        assert_eq!(
            render_error(&Error::NotAGitRepository, CWD),
            "error: not in a git repository: excuse hooks check nothing outside one\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain not_a_git_repository\n"
        );
    }

    #[test]
    fn invalid_arguments_returned_by_a_command() {
        assert_eq!(
            render_error(
                &Error::InvalidArguments {
                    message: "invalid range `lib/a.ex:0`: invalid line number".to_string()
                },
                CWD
            ),
            "error: invalid range `lib/a.ex:0`: invalid line number\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain invalid_arguments\n"
        );
    }

    #[test]
    fn a_refusal_of_add_points_to_each_kind_once_in_the_order_of_its_problems() {
        let error = Error::AddRefused {
            path: abs("test-excuses.txt"),
            problems: vec![
                add_problem((10, 12), add_overlap(15)),
                add_problem((3, 4), AddProblemKind::Covered { covered: vec![3] }),
                add_problem((20, 22), add_overlap(16)),
                add_problem(
                    (30, 31),
                    AddProblemKind::OverlapInRequest {
                        other: OtherRange {
                            range: abs("lib/a.ex:31"),
                        },
                    },
                ),
            ],
        };
        let text = render_error(&error, CWD);
        assert!(
            text.ends_with(
                "overlaps lib/a.ex:31, also in the request\n\
                 \n\
                 how to fix them:\n\
                 \x20 excuse explain add overlap\n\
                 \x20 excuse explain add covered\n\
                 \x20 excuse explain add overlap_in_request\n"
            ),
            "{text}"
        );
        assert!(!text.contains("excuse explain add_refused"), "{text}");
    }

    #[test]
    fn a_refusal_with_a_single_kind() {
        let error = Error::AddRefused {
            path: abs("test-excuses.txt"),
            problems: vec![
                add_problem((3, 4), AddProblemKind::Blank),
                add_problem((7, 8), AddProblemKind::Blank),
            ],
        };
        assert_eq!(
            render_error(&error, CWD),
            "error: cannot add to the excuse file test-excuses.txt: the request has 2 problems\n\
             \x20 lib/a.ex:3-4: only blank lines\n\
             \x20 lib/a.ex:7-8: only blank lines\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain add blank\n"
        );
    }

    #[test]
    fn a_refusal_of_rm() {
        let error = Error::RmRefused {
            path: abs("test-excuses.txt"),
            problems: vec![rm_overlap(2), not_found(7), not_found(9)],
        };
        assert_eq!(
            render_error(&error, CWD),
            "error: cannot remove from the excuse file test-excuses.txt: the request has 3 problems\n\
             \x20 lib/a.ex:2: no entry at this range, overlaps the entry lib/a.ex:2-3 at line 6\n\
             \x20 lib/b.ex:7: no entry at this range\n\
             \x20 lib/b.ex:9: no entry at this range\n\
             \n\
             how to fix them:\n\
             \x20 excuse explain rm overlap\n\
             \x20 excuse explain rm not_found\n"
        );
    }

    #[test]
    fn a_refusal_of_rehash_mixes_ranges_and_entries() {
        let error = Error::RehashRefused {
            path: abs("test-excuses.txt"),
            problems: vec![
                RehashProblem::Entry(RehashEntryProblem::MissingFile { entry: entry(4) }),
                RehashProblem::RangeNotFound(not_found(7)),
                RehashProblem::Entry(RehashEntryProblem::PastEndOfFile {
                    entry: entry(6),
                    file_lines: 4,
                }),
                RehashProblem::Entry(RehashEntryProblem::MissingFile { entry: entry(8) }),
            ],
        };
        let text = render_error(&error, CWD);
        assert!(
            text.ends_with(
                "\n\
                 how to fix them:\n\
                 \x20 excuse explain rehash missing_file\n\
                 \x20 excuse explain rehash not_found\n\
                 \x20 excuse explain rehash past_end_of_file\n"
            ),
            "{text}"
        );
    }
}
