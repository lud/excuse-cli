use super::*;
use crate::entry_checks::EntryCheckError;
use crate::excuse_hasher;
use crate::test_support::{Locked, TestDir};
use std::ops::RangeInclusive;
use std::os::unix::fs::symlink;

// The frontmatter of the test projects takes the first five lines of the excuse
// file, so its first body line is line 6. The report it configures does not
// exist: `show` never reads it.
const FRONTMATTER: &str =
    "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

fn numbered(count: u32) -> String {
    (1..=count).map(|n| format!("line {n}\n")).collect()
}

fn hash_of(content: impl AsRef<[u8]>, range: (u32, u32)) -> String {
    excuse_hasher::from_bytes(content.as_ref())
        .hash_range(range)
        .expect("a range inside the content")
}

fn written_range(path: &str, (start, end): (u32, u32)) -> String {
    if start == end {
        format!("{path}:{start}")
    } else {
        format!("{path}:{start}-{end}")
    }
}

// An entry line whose hash matches the range of `content`.
fn entry(path: &str, content: impl AsRef<[u8]>, range: (u32, u32), reason: &str) -> String {
    format!(
        "{} {} {reason}\n",
        written_range(path, range),
        hash_of(content, range)
    )
}

// An entry line with a hash that matches no code.
fn stale_entry(path: &str, range: (u32, u32), reason: &str) -> String {
    format!("{} 000000000000 {reason}\n", written_range(path, range))
}

fn project(files: &[(&str, &str)], body: &str) -> TestDir {
    let tmp = TestDir::new();
    for (path, content) in files {
        tmp.file(&format!("proj/{path}"), content);
    }
    tmp.file("proj/test-excuses.txt", format!("{FRONTMATTER}{body}"));
    tmp
}

fn page(page: u32, per_page: u32) -> Pages {
    Pages::Page {
        page: NonZeroU32::new(page).expect("a page"),
        per_page: NonZeroU32::new(per_page).expect("a page size"),
    }
}

fn options(cwd: &str) -> ShowOptions {
    ShowOptions {
        cwd: cwd.to_string(),
        exfile: None,
        paths: Vec::new(),
        snippets: Some(Snippets { context: 3 }),
        pages: page(1, 5),
    }
}

fn context(cwd: &str, context: u32) -> ShowOptions {
    ShowOptions {
        snippets: Some(Snippets { context }),
        ..options(cwd)
    }
}

fn run_with(options: &ShowOptions) -> (Result<ShowResponse, Error>, Vec<Warning>) {
    let mut warnings = Vec::new();
    let result = show(options, &mut |warning| warnings.push(warning));
    (result, warnings)
}

fn run(options: &ShowOptions) -> ShowResponse {
    match run_with(options).0 {
        Ok(response) => response,
        Err(err) => panic!("show failed: {err:?}"),
    }
}

fn error(options: &ShowOptions) -> Error {
    match run_with(options).0 {
        Err(err) => err,
        Ok(response) => panic!("expected an error, got {response:?}"),
    }
}

fn ranges(response: &ShowResponse) -> Vec<&str> {
    response
        .entries
        .iter()
        .map(|shown| shown.entry.range.as_str())
        .collect()
}

fn code(response: &ShowResponse, index: usize) -> &EntryCode {
    response.entries[index]
        .code
        .as_ref()
        .expect("the entry has code")
}

fn line(number: u32, text: &str, excused: bool) -> CodeLine {
    CodeLine {
        number,
        text: text.to_string(),
        excused,
    }
}

// The lines of a file made by `numbered`.
fn numbered_lines(shown: RangeInclusive<u32>, excused: RangeInclusive<u32>) -> Vec<CodeLine> {
    shown
        .map(|n| line(n, &format!("line {n}"), excused.contains(&n)))
        .collect()
}

mod entries {
    use super::*;

    #[test]
    fn an_entry_is_given_as_in_check() {
        let source = numbered(20);
        let tmp = project(
            &[("lib/a.ex", &source)],
            &entry("lib/a.ex", &source, (10, 12), "a reason"),
        );
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(response.status, Status::Ok);
        assert_eq!(response.excuse_file, "test-excuses.txt");
        assert_eq!(
            response.entries[0].entry,
            EntryRef {
                line: 6,
                range: "lib/a.ex:10-12".to_string(),
                path: "lib/a.ex".to_string(),
                start: 10,
                end: 12,
                hash: hash_of(&source, (10, 12)),
                reason: "a reason".to_string(),
            }
        );
    }

    #[test]
    fn entries_come_in_the_order_of_the_excuse_file() {
        let tmp = project(
            &[("lib/a.ex", "a\n"), ("lib/b.ex", "a\n")],
            &format!(
                "{}{}{}",
                entry("lib/b.ex", "a\n", (1, 1), "b"),
                entry("lib/a.ex", "a\n", (1, 1), "a"),
                entry("./lib/b.ex", "a\n", (1, 1), "b again"),
            ),
        );
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            ranges(&response),
            ["lib/b.ex:1", "lib/a.ex:1", "lib/b.ex:1"]
        );
        assert_eq!(
            response
                .entries
                .iter()
                .map(|shown| shown.entry.line)
                .collect::<Vec<_>>(),
            [6, 7, 8]
        );
        assert_eq!(response.matching, 3);
    }

    #[test]
    fn duplicate_entries_are_all_shown() {
        let line = entry("lib/a.ex", "a\n", (1, 1), "twice");
        let tmp = project(&[("lib/a.ex", "a\n")], &format!("{line}{line}"));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(ranges(&response), ["lib/a.ex:1", "lib/a.ex:1"]);
    }

    #[test]
    fn paths_are_relative_to_the_current_directory() {
        let tmp = project(
            &[("lib/a.ex", "a\n"), ("b.ex", "a\n")],
            &format!(
                "{}{}",
                entry("lib/a.ex", "a\n", (1, 1), "a"),
                entry("b.ex", "a\n", (1, 1), "b")
            ),
        );
        let response = run(&options(&tmp.path("proj/lib")));
        assert_eq!(response.excuse_file, "../test-excuses.txt");
        assert_eq!(ranges(&response), ["a.ex:1", "../b.ex:1"]);
        assert_eq!(response.entries[1].entry.path, "../b.ex");
    }

    #[test]
    fn a_path_needing_quotes_is_quoted_in_the_range() {
        let tmp = project(
            &[("lib/my file.ex", "a\n")],
            &entry("\"lib/my file.ex\"", "a\n", (1, 1), "spaced"),
        );
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(ranges(&response), ["\"lib/my file.ex\":1"]);
        assert_eq!(response.entries[0].entry.path, "lib/my file.ex");
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![line(1, "a", true)])
        );
    }

    #[test]
    fn an_excuse_file_without_entries() {
        let tmp = project(&[], "");
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(response.entries, vec![]);
        assert_eq!(response.matching, 0);
    }

    #[test]
    fn the_exfile_option() {
        let tmp = TestDir::new();
        tmp.file("proj/sub/a.ex", "a\n");
        tmp.file(
            "proj/sub/excuses.txt",
            format!("{FRONTMATTER}{}", entry("a.ex", "a\n", (1, 1), "a")),
        );
        let response = run(&ShowOptions {
            exfile: Some("sub/excuses.txt".to_string()),
            ..options(&tmp.path("proj"))
        });
        assert_eq!(response.excuse_file, "sub/excuses.txt");
        assert_eq!(ranges(&response), ["sub/a.ex:1"]);
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![line(1, "a", true)])
        );
    }

    #[test]
    fn unknown_frontmatter_keys_are_warned() {
        let tmp = TestDir::new();
        tmp.file(
            "proj/test-excuses.txt",
            "+++\nversion = 2\nfoo = 1\nbar = 2\n+++\n",
        );
        let (result, warnings) = run_with(&options(&tmp.path("proj")));
        result.expect("a response");
        assert_eq!(
            warnings,
            [
                Warning::UnknownFrontmatterKey {
                    key: "foo".to_string()
                },
                Warning::UnknownFrontmatterKey {
                    key: "bar".to_string()
                },
            ]
        );
    }

    #[test]
    fn no_excuse_file() {
        let tmp = TestDir::new();
        match error(&options(&tmp.dir("empty"))) {
            Error::Discovery(_) => {}
            other => panic!("expected no excuse file, got {other:?}"),
        }
    }

    #[test]
    fn an_invalid_excuse_file() {
        let tmp = project(&[], "not an entry\n");
        match error(&options(&tmp.path("proj"))) {
            Error::ExcuseFileInvalid { .. } => {}
            other => panic!("expected an invalid excuse file, got {other:?}"),
        }
    }
}

mod without_snippets {
    use super::*;

    fn no_snippets(cwd: &str) -> ShowOptions {
        ShowOptions {
            snippets: None,
            ..options(cwd)
        }
    }

    #[test]
    fn entries_have_no_code() {
        let source = numbered(5);
        let tmp = project(
            &[("lib/a.ex", &source)],
            &format!(
                "{}{}",
                entry("lib/a.ex", &source, (1, 2), "sound"),
                stale_entry("lib/a.ex", (4, 5), "stale")
            ),
        );
        let response = run(&no_snippets(&tmp.path("proj")));
        assert_eq!(ranges(&response), ["lib/a.ex:1-2", "lib/a.ex:4-5"]);
        assert!(response.entries.iter().all(|shown| shown.code.is_none()));
    }

    #[test]
    fn no_source_is_read() {
        let tmp = project(
            &[("lib/locked.ex", "a\n")],
            &format!(
                "{}{}",
                entry("lib/locked.ex", "a\n", (1, 1), "unreadable"),
                stale_entry("lib/missing.ex", (1, 1), "missing")
            ),
        );
        let _lock = Locked::new(&tmp.path("proj/lib/locked.ex"));
        let response = run(&no_snippets(&tmp.path("proj")));
        assert_eq!(ranges(&response), ["lib/locked.ex:1", "lib/missing.ex:1"]);
    }

    #[test]
    fn every_entry_with_all() {
        let body: String = (1..=12)
            .map(|n| stale_entry(&format!("lib/{n}.ex"), (1, 1), "r"))
            .collect();
        let tmp = project(&[], &body);
        let response = run(&ShowOptions {
            pages: Pages::All,
            ..no_snippets(&tmp.path("proj"))
        });
        assert_eq!(response.entries.len(), 12);
        assert_eq!(response.matching, 12);
        assert_eq!(response.pages, Pages::All);
    }
}

mod filtering {
    use super::*;

    fn tree() -> TestDir {
        let body: String = [
            "lib/a.ex",
            "lib2/c.ex",
            "lib/sub/b.ex",
            "libx.ex",
            "test/t.ex",
            "lib/a.ex",
        ]
        .iter()
        .map(|path| stale_entry(path, (1, 1), "r"))
        .collect();
        project(&[], &body)
    }

    fn filtered(cwd: &str, paths: &[&str]) -> ShowOptions {
        ShowOptions {
            paths: paths.iter().map(|path| path.to_string()).collect(),
            snippets: None,
            pages: Pages::All,
            ..options(cwd)
        }
    }

    #[test]
    fn a_file() {
        let tmp = tree();
        let response = run(&filtered(&tmp.path("proj"), &["lib/a.ex"]));
        assert_eq!(ranges(&response), ["lib/a.ex:1", "lib/a.ex:1"]);
        assert_eq!(response.matching, 2);
    }

    #[test]
    fn a_directory_matches_by_whole_segments() {
        let tmp = tree();
        let response = run(&filtered(&tmp.path("proj"), &["lib"]));
        assert_eq!(
            ranges(&response),
            ["lib/a.ex:1", "lib/sub/b.ex:1", "lib/a.ex:1"]
        );
    }

    #[test]
    fn a_directory_with_a_trailing_slash() {
        let tmp = tree();
        let response = run(&filtered(&tmp.path("proj"), &["lib/"]));
        assert_eq!(
            ranges(&response),
            ["lib/a.ex:1", "lib/sub/b.ex:1", "lib/a.ex:1"]
        );
    }

    #[test]
    fn paths_are_resolved_from_the_current_directory() {
        let tmp = tree();
        tmp.dir("proj/lib");
        let response = run(&filtered(
            &tmp.path("proj/lib"),
            &["sub", "../test/./x/../t.ex"],
        ));
        assert_eq!(ranges(&response), ["sub/b.ex:1", "../test/t.ex:1"]);
    }

    #[test]
    fn entries_written_with_other_spellings_match() {
        let tmp = project(
            &[],
            &format!(
                "{}{}",
                stale_entry("./lib/a.ex", (1, 1), "r"),
                stale_entry("lib/../lib/a.ex", (2, 2), "r")
            ),
        );
        let response = run(&filtered(&tmp.path("proj"), &["lib/a.ex"]));
        assert_eq!(ranges(&response), ["lib/a.ex:1", "lib/a.ex:2"]);
    }

    #[test]
    fn several_paths_keep_the_order_of_the_excuse_file_and_show_an_entry_once() {
        let tmp = tree();
        let response = run(&filtered(
            &tmp.path("proj"),
            &["test", "lib", "lib/a.ex", "libx.ex"],
        ));
        assert_eq!(
            ranges(&response),
            [
                "lib/a.ex:1",
                "lib/sub/b.ex:1",
                "libx.ex:1",
                "test/t.ex:1",
                "lib/a.ex:1"
            ]
        );
    }

    #[test]
    fn a_path_matching_nothing_is_not_refused() {
        let tmp = tree();
        let response = run(&filtered(&tmp.path("proj"), &["nothing/here.ex"]));
        assert_eq!(response.entries, vec![]);
        assert_eq!(response.matching, 0);
    }

    #[test]
    fn the_directory_of_the_excuse_file_matches_every_entry() {
        let tmp = tree();
        let response = run(&filtered(&tmp.path("proj"), &["."]));
        assert_eq!(response.matching, 6);
        let response = run(&filtered(&tmp.dir("proj/lib2"), &[".."]));
        assert_eq!(response.matching, 6);
    }

    #[test]
    fn a_path_outside_the_directory_of_the_excuse_file() {
        let tmp = project(
            &[],
            &format!(
                "{}{}",
                stale_entry("../other/a.ex", (1, 1), "outside"),
                stale_entry("lib/a.ex", (1, 1), "inside")
            ),
        );
        let response = run(&filtered(&tmp.path("proj"), &["../other"]));
        assert_eq!(ranges(&response), ["../other/a.ex:1"]);
        let response = run(&filtered(&tmp.path("proj"), &[".."]));
        assert_eq!(ranges(&response), ["../other/a.ex:1", "lib/a.ex:1"]);
    }

    #[test]
    fn paths_are_compared_as_text() {
        let tmp = tree();
        let response = run(&filtered(&tmp.path("proj"), &["lib/a"]));
        assert_eq!(response.matching, 0);
    }

    #[test]
    fn pages_count_the_matching_entries() {
        let tmp = tree();
        let response = run(&ShowOptions {
            pages: page(2, 2),
            ..filtered(&tmp.path("proj"), &["lib"])
        });
        assert_eq!(ranges(&response), ["lib/a.ex:1"]);
        assert_eq!(response.matching, 3);
    }
}

mod pages {
    use super::*;

    // Twelve entries on `lib/1.ex` to `lib/12.ex`, which do not exist.
    fn twelve() -> TestDir {
        let body: String = (1..=12)
            .map(|n| stale_entry(&format!("lib/{n}.ex"), (1, 1), "r"))
            .collect();
        project(&[], &body)
    }

    fn paged(cwd: &str, pages: Pages) -> ShowResponse {
        run(&ShowOptions {
            pages,
            snippets: None,
            ..options(cwd)
        })
    }

    #[test]
    fn the_first_page() {
        let tmp = twelve();
        let response = paged(&tmp.path("proj"), page(1, 5));
        assert_eq!(
            ranges(&response),
            [
                "lib/1.ex:1",
                "lib/2.ex:1",
                "lib/3.ex:1",
                "lib/4.ex:1",
                "lib/5.ex:1"
            ]
        );
        assert_eq!(response.matching, 12);
        assert_eq!(response.pages, page(1, 5));
    }

    #[test]
    fn a_middle_page() {
        let tmp = twelve();
        let response = paged(&tmp.path("proj"), page(2, 5));
        assert_eq!(
            ranges(&response),
            [
                "lib/6.ex:1",
                "lib/7.ex:1",
                "lib/8.ex:1",
                "lib/9.ex:1",
                "lib/10.ex:1"
            ]
        );
    }

    #[test]
    fn the_last_page_holds_what_is_left() {
        let tmp = twelve();
        let response = paged(&tmp.path("proj"), page(3, 5));
        assert_eq!(ranges(&response), ["lib/11.ex:1", "lib/12.ex:1"]);
        assert_eq!(response.matching, 12);
    }

    #[test]
    fn a_page_after_the_last_one_is_empty() {
        let tmp = twelve();
        for number in [4, 1000, u32::MAX] {
            let response = paged(&tmp.path("proj"), page(number, 5));
            assert_eq!(response.entries, vec![], "page {number}");
            assert_eq!(response.matching, 12);
            assert_eq!(response.pages, page(number, 5));
        }
    }

    #[test]
    fn huge_pages() {
        let tmp = twelve();
        let response = paged(&tmp.path("proj"), page(1, u32::MAX));
        assert_eq!(response.entries.len(), 12);
        let response = paged(&tmp.path("proj"), page(u32::MAX, u32::MAX));
        assert_eq!(response.entries, vec![]);
    }

    #[test]
    fn a_page_of_one() {
        let tmp = twelve();
        let response = paged(&tmp.path("proj"), page(12, 1));
        assert_eq!(ranges(&response), ["lib/12.ex:1"]);
    }

    #[test]
    fn a_page_that_fits_exactly() {
        let tmp = twelve();
        let response = paged(&tmp.path("proj"), page(2, 6));
        assert_eq!(response.entries.len(), 6);
        assert_eq!(response.entries[5].entry.range, "lib/12.ex:1");
        let response = paged(&tmp.path("proj"), page(3, 6));
        assert_eq!(response.entries, vec![]);
    }

    #[test]
    fn all() {
        let tmp = twelve();
        let response = paged(&tmp.path("proj"), Pages::All);
        assert_eq!(response.entries.len(), 12);
        assert_eq!(response.pages, Pages::All);
    }

    #[test]
    fn only_the_sources_of_the_page_are_read() {
        let tmp = project(
            &[("lib/a.ex", "a\n"), ("lib/locked.ex", "a\n")],
            &format!(
                "{}{}",
                entry("lib/a.ex", "a\n", (1, 1), "first"),
                entry("lib/locked.ex", "a\n", (1, 1), "second")
            ),
        );
        let _lock = Locked::new(&tmp.path("proj/lib/locked.ex"));
        let response = run(&ShowOptions {
            pages: page(1, 1),
            ..options(&tmp.path("proj"))
        });
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![line(1, "a", true)])
        );

        match error(&ShowOptions {
            pages: page(2, 1),
            ..options(&tmp.path("proj"))
        }) {
            Error::Source(EntryCheckError::Unreadable { path, .. }) => {
                assert_eq!(path, tmp.path("proj/lib/locked.ex"))
            }
            other => panic!("expected an unreadable source, got {other:?}"),
        }
    }
}

mod snippets {
    use super::*;

    fn one_entry(source: &str, range: (u32, u32)) -> TestDir {
        project(
            &[("lib/a.ex", source)],
            &entry("lib/a.ex", source, range, "r"),
        )
    }

    #[test]
    fn the_range_alone_without_context() {
        let source = numbered(20);
        let tmp = one_entry(&source, (10, 12));
        let response = run(&context(&tmp.path("proj"), 0));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(numbered_lines(10..=12, 10..=12))
        );
    }

    #[test]
    fn three_lines_of_context_by_default() {
        let source = numbered(20);
        let tmp = one_entry(&source, (10, 12));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(numbered_lines(7..=15, 10..=12))
        );
    }

    #[test]
    fn a_single_line() {
        let source = numbered(20);
        let tmp = one_entry(&source, (10, 10));
        let response = run(&context(&tmp.path("proj"), 1));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(numbered_lines(9..=11, 10..=10))
        );
    }

    #[test]
    fn the_context_stops_at_the_first_line() {
        let source = numbered(20);
        let tmp = one_entry(&source, (2, 3));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(numbered_lines(1..=6, 2..=3))
        );
    }

    #[test]
    fn the_context_stops_at_the_last_line() {
        let source = numbered(20);
        let tmp = one_entry(&source, (19, 20));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(numbered_lines(16..=20, 19..=20))
        );
    }

    #[test]
    fn a_context_larger_than_the_file() {
        let source = numbered(4);
        let tmp = one_entry(&source, (2, 2));
        for size in [10, u32::MAX] {
            let response = run(&context(&tmp.path("proj"), size));
            assert_eq!(
                code(&response, 0),
                &EntryCode::Sound(numbered_lines(1..=4, 2..=2)),
                "context {size}"
            );
        }
    }

    #[test]
    fn a_file_of_one_line() {
        let tmp = one_entry("only\n", (1, 1));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![line(1, "only", true)])
        );
    }

    #[test]
    fn a_file_without_a_final_newline() {
        let tmp = one_entry("a\nb\nlast", (3, 3));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![
                line(1, "a", false),
                line(2, "b", false),
                line(3, "last", true)
            ])
        );
    }

    #[test]
    fn a_final_newline_adds_no_line() {
        let tmp = one_entry("a\nb\n", (1, 1));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![line(1, "a", true), line(2, "b", false)])
        );
    }

    #[test]
    fn crlf_line_ends() {
        let tmp = one_entry("a\r\nb\r\nc\r\n", (2, 2));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![
                line(1, "a", false),
                line(2, "b", true),
                line(3, "c", false)
            ])
        );
    }

    #[test]
    fn a_bom_is_dropped() {
        let tmp = one_entry("\u{feff}first\nsecond\n", (1, 1));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![line(1, "first", true), line(2, "second", false)])
        );
    }

    #[test]
    fn trailing_whitespace_is_dropped_and_indentation_kept() {
        let tmp = one_entry("  a  \n\tb\t\nc \r\n", (1, 3));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![
                line(1, "  a", true),
                line(2, "\tb", true),
                line(3, "c", true)
            ])
        );
    }

    #[test]
    fn a_lone_carriage_return_inside_a_line_is_kept() {
        let tmp = one_entry("10%\r100%\n", (1, 1));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![line(1, "10%\r100%", true)])
        );
    }

    #[test]
    fn empty_and_whitespace_lines() {
        let tmp = one_entry("a\n\n   \nb\n", (2, 3));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![
                line(1, "a", false),
                line(2, "", true),
                line(3, "", true),
                line(4, "b", false)
            ])
        );
    }

    #[test]
    fn bytes_that_are_not_utf8_are_replaced() {
        let source: &[u8] = b"caf\xe9\n\xff\xfe\n";
        let tmp = project(&[], &entry("lib/a.ex", source, (2, 2), "r"));
        tmp.file("proj/lib/a.ex", source);
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![
                line(1, "caf\u{fffd}", false),
                line(2, "\u{fffd}\u{fffd}", true)
            ])
        );
    }

    #[test]
    fn line_numbers_of_a_long_file() {
        let source = numbered(12_000);
        let tmp = one_entry(&source, (10_000, 10_001));
        let response = run(&context(&tmp.path("proj"), 1));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(numbered_lines(9_999..=10_002, 10_000..=10_001))
        );
    }

    #[test]
    fn entries_of_the_same_file_each_get_their_code() {
        let source = numbered(10);
        let tmp = project(
            &[("lib/a.ex", &source)],
            &format!(
                "{}{}",
                entry("lib/a.ex", &source, (2, 3), "first"),
                entry("lib/a.ex", &source, (4, 4), "overlapping context")
            ),
        );
        let response = run(&context(&tmp.path("proj"), 1));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(numbered_lines(1..=4, 2..=3))
        );
        assert_eq!(
            code(&response, 1),
            &EntryCode::Sound(numbered_lines(3..=5, 4..=4))
        );
    }

    #[test]
    fn a_symlink_to_a_file_is_followed() {
        let source = numbered(3);
        let tmp = project(
            &[("real.ex", &source)],
            &entry("lib/link.ex", &source, (2, 2), "r"),
        );
        tmp.dir("proj/lib");
        symlink(tmp.path("proj/real.ex"), tmp.path("proj/lib/link.ex")).expect("a symlink");
        let response = run(&context(&tmp.path("proj"), 0));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(numbered_lines(2..=2, 2..=2))
        );
    }
}

mod states {
    use super::*;

    #[test]
    fn a_stale_entry_shows_the_code_now_at_its_range() {
        let source = numbered(20);
        let tmp = project(
            &[("lib/a.ex", &source)],
            &stale_entry("lib/a.ex", (10, 11), "changed"),
        );
        let response = run(&context(&tmp.path("proj"), 1));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Stale(numbered_lines(9..=12, 10..=11))
        );
    }

    #[test]
    fn re_indented_code_is_stale() {
        let tmp = project(
            &[("lib/a.ex", "  a\n")],
            &entry("lib/a.ex", "a\n", (1, 1), "indented since"),
        );
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Stale(vec![line(1, "  a", true)])
        );
    }

    #[test]
    fn code_that_only_gained_trailing_whitespace_is_sound() {
        let tmp = project(
            &[("lib/a.ex", "a  \r\n")],
            &entry("lib/a.ex", "a\n", (1, 1), "same code"),
        );
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::Sound(vec![line(1, "a", true)])
        );
    }

    #[test]
    fn past_the_end_of_the_file() {
        let tmp = project(
            &[("lib/a.ex", &numbered(40))],
            &stale_entry("lib/a.ex", (39, 41), "r"),
        );
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::PastEndOfFile { file_lines: 40 }
        );
    }

    #[test]
    fn an_empty_file_has_no_line() {
        let tmp = project(&[("lib/a.ex", "")], &stale_entry("lib/a.ex", (1, 1), "r"));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::PastEndOfFile { file_lines: 0 }
        );
    }

    #[test]
    fn past_the_end_comes_before_stale() {
        let source = numbered(3);
        let tmp = project(
            &[("lib/a.ex", &source)],
            &format!("lib/a.ex:3-4 {} r\n", hash_of(&source, (3, 3))),
        );
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            code(&response, 0),
            &EntryCode::PastEndOfFile { file_lines: 3 }
        );
    }

    #[test]
    fn a_missing_file() {
        let tmp = project(&[], &stale_entry("lib/missing.ex", (1, 1), "r"));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(code(&response, 0), &EntryCode::MissingFile);
    }

    #[test]
    fn a_path_going_through_a_file_is_missing() {
        let tmp = project(
            &[("lib/a.ex", "a\n")],
            &stale_entry("lib/a.ex/b.ex", (1, 1), "r"),
        );
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(code(&response, 0), &EntryCode::MissingFile);
    }

    #[test]
    fn a_broken_symlink_is_missing() {
        let tmp = project(&[], &stale_entry("lib/link.ex", (1, 1), "r"));
        tmp.dir("proj/lib");
        symlink(tmp.path("proj/nowhere.ex"), tmp.path("proj/lib/link.ex")).expect("a symlink");
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(code(&response, 0), &EntryCode::MissingFile);
    }

    #[test]
    fn a_directory_is_not_a_file() {
        let tmp = project(&[], &stale_entry("lib", (1, 1), "r"));
        tmp.dir("proj/lib");
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(code(&response, 0), &EntryCode::NotAFile);
    }

    #[test]
    fn a_path_ending_with_a_slash_is_not_a_file() {
        let tmp = project(
            &[("lib/a.ex", "a\n")],
            &stale_entry("lib/a.ex/", (1, 1), "r"),
        );
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(code(&response, 0), &EntryCode::NotAFile);
    }

    #[test]
    fn outside_the_directory_of_the_excuse_file_nothing_is_read() {
        let tmp = project(&[], &entry("../outside.ex", "a\n", (1, 1), "r"));
        tmp.file("outside.ex", "a\n");
        let _lock = Locked::new(&tmp.path("outside.ex"));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(code(&response, 0), &EntryCode::OutsideRoot);
    }

    #[test]
    fn an_unreadable_source_is_an_error() {
        let tmp = project(
            &[("lib/a.ex", "a\n")],
            &entry("lib/a.ex", "a\n", (1, 1), "r"),
        );
        let _lock = Locked::new(&tmp.path("proj/lib/a.ex"));
        match error(&options(&tmp.path("proj"))) {
            Error::Source(EntryCheckError::Unreadable { path, .. }) => {
                assert_eq!(path, tmp.path("proj/lib/a.ex"))
            }
            other => panic!("expected an unreadable source, got {other:?}"),
        }
    }

    #[test]
    fn states_of_several_entries() {
        let source = numbered(3);
        let tmp = project(
            &[("lib/a.ex", &source)],
            &format!(
                "{}{}{}",
                stale_entry("lib/missing.ex", (1, 1), "missing"),
                entry("lib/a.ex", &source, (1, 1), "sound"),
                stale_entry("lib/a.ex", (3, 3), "stale"),
            ),
        );
        let response = run(&context(&tmp.path("proj"), 0));
        assert_eq!(code(&response, 0), &EntryCode::MissingFile);
        assert_eq!(
            code(&response, 1),
            &EntryCode::Sound(numbered_lines(1..=1, 1..=1))
        );
        assert_eq!(
            code(&response, 2),
            &EntryCode::Stale(numbered_lines(3..=3, 3..=3))
        );
    }
}

mod json {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_response_is_the_entries_alone() {
        let source = numbered(20);
        let tmp = project(
            &[("lib/a.ex", &source)],
            &entry("lib/a.ex", &source, (10, 12), "a reason"),
        );
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            serde_json::to_value(&response).expect("encoding"),
            json!({
                "status": "ok",
                "excuse_file": "test-excuses.txt",
                "entries": [{
                    "line": 6,
                    "range": "lib/a.ex:10-12",
                    "path": "lib/a.ex",
                    "start": 10,
                    "end": 12,
                    "hash": hash_of(&source, (10, 12)),
                    "reason": "a reason",
                }],
            })
        );
    }

    #[test]
    fn keys_are_written_in_a_fixed_order() {
        let tmp = project(&[], &stale_entry("lib/a.ex", (1, 1), "r"));
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            serde_json::to_string(&response).expect("encoding"),
            r#"{"status":"ok","excuse_file":"test-excuses.txt","entries":[{"line":6,"range":"lib/a.ex:1","path":"lib/a.ex","start":1,"end":1,"hash":"000000000000","reason":"r"}]}"#
        );
    }

    #[test]
    fn no_entries() {
        let tmp = project(&[], "");
        let response = run(&options(&tmp.path("proj")));
        assert_eq!(
            serde_json::to_value(&response).expect("encoding"),
            json!({"status": "ok", "excuse_file": "test-excuses.txt", "entries": []})
        );
    }
}
