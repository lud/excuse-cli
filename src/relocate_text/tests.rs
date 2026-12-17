use super::*;
use crate::check::{EntryRef, OtherEntry};
use crate::exit_codes::Status;
use crate::relocate::{MatchRange, MovedEntry, Unresolved};

fn entry(line: u32, range: &str, reason: &str) -> EntryRef {
    EntryRef {
        line,
        range: range.to_string(),
        path: "unused/in/text.ex".to_string(),
        start: 1,
        end: 1,
        hash: "a1b2c3d4e5f6".to_string(),
        reason: reason.to_string(),
    }
}

fn moved(line: u32, range: &str, reason: &str, previous_range: &str) -> MovedEntry {
    MovedEntry {
        entry: entry(line, range, reason),
        previous_range: previous_range.to_string(),
    }
}

fn at(range: &str) -> MatchRange {
    MatchRange {
        range: range.to_string(),
        path: "unused/in/text.ex".to_string(),
        start: 1,
        end: 1,
    }
}

fn others(entries: &[(u32, &str)]) -> Vec<OtherEntry> {
    entries
        .iter()
        .map(|(line, range)| OtherEntry {
            line: *line,
            range: range.to_string(),
        })
        .collect()
}

fn response(moved: Vec<MovedEntry>, unresolved: Vec<Unresolved>, limit: u32) -> RelocateResponse {
    let status = if unresolved.is_empty() {
        Status::Ok
    } else {
        Status::ProblemsFound
    };
    RelocateResponse {
        status,
        excuse_file: "test-excuses.txt".to_string(),
        moved,
        unresolved,
        max_entry_problems_shown: limit,
    }
}

// The text without its pointers to `excuse explain`, whose form is checked here and whose
// content is checked in the `pointers` module.
fn render(response: &RelocateResponse) -> String {
    let text = render_relocate(response);
    if response.unresolved.is_empty() {
        return text;
    }
    let (before, after) = text
        .rsplit_once("\nhow to fix ")
        .unwrap_or_else(|| panic!("no pointer to excuse explain: {text:?}"));
    let before = before
        .strip_suffix('\n')
        .unwrap_or_else(|| panic!("no blank line before the pointers: {text:?}"));
    let (heading, mut rest) = after
        .split_once(":\n")
        .unwrap_or_else(|| panic!("no heading: {text:?}"));
    let mut commands = 0;
    while let Some(line_rest) = rest.strip_prefix("  excuse explain relocate ") {
        let (_, next) = line_rest
            .split_once('\n')
            .unwrap_or_else(|| panic!("no newline after a pointer: {text:?}"));
        rest = next;
        commands += 1;
    }
    assert!(commands > 0, "no command after the heading: {text:?}");
    assert_eq!(rest, "", "text after the pointers: {text:?}");
    let expected = if commands == 1 { "it" } else { "them" };
    assert_eq!(heading, expected, "{text:?}");
    format!("{before}\n")
}

fn several_matches(line: u32, count: usize, match_count: u32) -> Unresolved {
    Unresolved::SeveralMatches {
        entry: entry(line, "lib/b.ex:1", "r"),
        matches: (1..=count)
            .map(|index| at(&format!("lib/b.ex:{}", index * 6 - 3)))
            .collect(),
        match_count,
    }
}

#[test]
fn response_from_the_spec() {
    let text = render(&response(
        vec![moved(6, "lib/a.ex:14-16", "Debug helper", "lib/a.ex:10-12")],
        vec![
            Unresolved::NoMatch {
                entry: entry(7, "lib/a.ex:20-22", "Unreachable"),
            },
            Unresolved::SeveralMatches {
                entry: entry(8, "lib/b.ex:1", "Debug helper"),
                matches: [
                    "lib/b.ex:3",
                    "lib/b.ex:9",
                    "lib/b.ex:15",
                    "lib/b.ex:21",
                    "lib/b.ex:27",
                ]
                .iter()
                .map(|range| at(range))
                .collect(),
                match_count: 7,
            },
            Unresolved::Overlap {
                entry: entry(9, "lib/c.ex:1-2", "Legacy"),
                target: at("lib/c.ex:5-6"),
                entries: others(&[(12, "lib/c.ex:6")]),
            },
            Unresolved::RepeatedMatch {
                entry: entry(13, "lib/d.ex:1", "Duplicate"),
                target: at("lib/d.ex:3"),
                entries: others(&[(14, "lib/d.ex:1")]),
            },
        ],
        5,
    ));
    assert_eq!(
        text,
        "status: problems_found\n\
         excuse_file: test-excuses.txt\n\
         moved: 1\n\
         \x20 - entry: lib/a.ex:14-16\n\
         \x20   line: 6\n\
         \x20   reason: Debug helper\n\
         \x20   previous_range: lib/a.ex:10-12\n\
         unresolved: 4\n\
         \x20 - kind: no_match\n\
         \x20   entry: lib/a.ex:20-22\n\
         \x20   line: 7\n\
         \x20   reason: Unreachable\n\
         \x20 - kind: several_matches\n\
         \x20   entry: lib/b.ex:1\n\
         \x20   line: 8\n\
         \x20   reason: Debug helper\n\
         \x20   matches: lib/b.ex:3, lib/b.ex:9, lib/b.ex:15, lib/b.ex:21, lib/b.ex:27 and 2 others\n\
         \x20 - kind: overlap\n\
         \x20   entry: lib/c.ex:1-2\n\
         \x20   line: 9\n\
         \x20   reason: Legacy\n\
         \x20   match: lib/c.ex:5-6\n\
         \x20   entries: lib/c.ex:6 at line 12\n\
         \x20 - kind: repeated_match\n\
         \x20   entry: lib/d.ex:1\n\
         \x20   line: 13\n\
         \x20   reason: Duplicate\n\
         \x20   match: lib/d.ex:3\n\
         \x20   entries: lib/d.ex:1 at line 14\n"
    );
}

#[test]
fn nothing_to_do() {
    assert_eq!(
        render(&response(vec![], vec![], 5)),
        "status: ok\nexcuse_file: test-excuses.txt\nmoved: 0\nunresolved: 0\n"
    );
}

#[test]
fn every_moved_entry_is_printed_in_order() {
    let entries: Vec<MovedEntry> = (1..=300)
        .map(|line| {
            moved(
                line + 5,
                &format!("lib/a.ex:{}", line + 1),
                "r",
                &format!("lib/a.ex:{line}"),
            )
        })
        .collect();
    let text = render(&response(entries, vec![], 0));
    assert_eq!(text.lines().count(), 3 + 300 * 4 + 1);
    assert!(
        text.starts_with(
            "status: ok\nexcuse_file: test-excuses.txt\nmoved: 300\n  - entry: lib/a.ex:2\n    line: 6\n    reason: r\n    previous_range: lib/a.ex:1\n"
        ),
        "{text}"
    );
    assert!(
        text.ends_with("    previous_range: lib/a.ex:300\nunresolved: 0\n"),
        "{text}"
    );
}

#[test]
fn unresolved_entries_are_cut_after_the_limit() {
    let unresolved: Vec<Unresolved> = (1..=4)
        .map(|line| Unresolved::NoMatch {
            entry: entry(line + 5, &format!("lib/a.ex:{line}"), "r"),
        })
        .collect();
    assert_eq!(
        render(&response(vec![], unresolved.clone(), 2)),
        "status: problems_found\n\
         excuse_file: test-excuses.txt\n\
         moved: 0\n\
         unresolved: 4\n\
         \x20 - kind: no_match\n\
         \x20   entry: lib/a.ex:1\n\
         \x20   line: 6\n\
         \x20   reason: r\n\
         \x20 - kind: no_match\n\
         \x20   entry: lib/a.ex:2\n\
         \x20   line: 7\n\
         \x20   reason: r\n\
         \x20 and 2 other problems\n"
    );
    assert!(
        render(&response(vec![], unresolved.clone(), 3))
            .ends_with("    reason: r\n  and 1 other problem\n")
    );
    assert!(render(&response(vec![], unresolved.clone(), 4)).ends_with("    reason: r\n"));
    assert!(render(&response(vec![], unresolved.clone(), 100)).ends_with("    reason: r\n"));
    assert_eq!(
        render(&response(vec![], unresolved, 0)),
        "status: problems_found\nexcuse_file: test-excuses.txt\nmoved: 0\nunresolved: 4\n"
    );
}

#[test]
fn the_limit_does_not_apply_to_moved_entries() {
    let text = render(&response(
        vec![
            moved(6, "lib/a.ex:2", "r", "lib/a.ex:1"),
            moved(7, "lib/a.ex:4", "r", "lib/a.ex:3"),
        ],
        vec![],
        0,
    ));
    assert_eq!(text.matches("  - entry:").count(), 2, "{text}");
}

#[test]
fn matches_end_with_the_number_of_the_others() {
    let line = |unresolved: Unresolved| -> String {
        render(&response(vec![], vec![unresolved], 5))
            .lines()
            .find(|line| line.starts_with("    matches: "))
            .expect("a matches line")
            .to_string()
    };
    assert_eq!(
        line(several_matches(6, 2, 2)),
        "    matches: lib/b.ex:3, lib/b.ex:9"
    );
    assert_eq!(
        line(several_matches(6, 5, 5)),
        "    matches: lib/b.ex:3, lib/b.ex:9, lib/b.ex:15, lib/b.ex:21, lib/b.ex:27"
    );
    assert_eq!(
        line(several_matches(6, 5, 6)),
        "    matches: lib/b.ex:3, lib/b.ex:9, lib/b.ex:15, lib/b.ex:21, lib/b.ex:27 and 1 other"
    );
    assert_eq!(
        line(several_matches(6, 5, 5000)),
        "    matches: lib/b.ex:3, lib/b.ex:9, lib/b.ex:15, lib/b.ex:21, lib/b.ex:27 and 4995 others"
    );
}

#[test]
fn entries_of_a_conflict_are_joined() {
    let text = render(&response(
        vec![],
        vec![
            Unresolved::Overlap {
                entry: entry(6, "lib/a.ex:1-3", "r"),
                target: at("lib/a.ex:4-6"),
                entries: others(&[(7, "lib/a.ex:6"), (8, "lib/a.ex:4"), (9, "lib/a.ex:5-7")]),
            },
            Unresolved::RepeatedMatch {
                entry: entry(10, "lib/b.ex:1", "r"),
                target: at("lib/b.ex:4"),
                entries: others(&[(11, "lib/b.ex:3"), (12, "lib/b.ex:5")]),
            },
        ],
        5,
    ));
    assert!(
        text.contains(
            "    entries: lib/a.ex:6 at line 7, lib/a.ex:4 at line 8, lib/a.ex:5-7 at line 9\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("    entries: lib/b.ex:3 at line 11, lib/b.ex:5 at line 12\n"),
        "{text}"
    );
}

#[test]
fn reasons_and_ranges_are_printed_as_they_are() {
    let text = render(&response(
        vec![moved(
            6,
            "\"lib/my file.ex\":3-4",
            "Uses `x` and \"quotes\" \\ ünïcode # #",
            "\"lib/my file.ex\":1-2",
        )],
        vec![Unresolved::NoMatch {
            entry: entry(7, "../other/a.ex:3", "Sibling"),
        }],
        5,
    ));
    assert_eq!(
        text,
        "status: problems_found\n\
         excuse_file: test-excuses.txt\n\
         moved: 1\n\
         \x20 - entry: \"lib/my file.ex\":3-4\n\
         \x20   line: 6\n\
         \x20   reason: Uses `x` and \"quotes\" \\ ünïcode # #\n\
         \x20   previous_range: \"lib/my file.ex\":1-2\n\
         unresolved: 1\n\
         \x20 - kind: no_match\n\
         \x20   entry: ../other/a.ex:3\n\
         \x20   line: 7\n\
         \x20   reason: Sibling\n"
    );
}

mod pointers {
    use super::*;

    fn no_match(line: u32) -> Unresolved {
        Unresolved::NoMatch {
            entry: entry(line, "lib/a.ex:20-22", "r"),
        }
    }

    fn repeated_match(line: u32) -> Unresolved {
        Unresolved::RepeatedMatch {
            entry: entry(line, "lib/d.ex:1", "r"),
            target: at("lib/d.ex:3"),
            entries: others(&[(line + 1, "lib/d.ex:1")]),
        }
    }

    #[test]
    fn no_pointer_without_unresolved_entries() {
        let text = render_relocate(&response(
            vec![moved(6, "lib/a.ex:14-16", "r", "lib/a.ex:10-12")],
            vec![],
            5,
        ));
        assert!(!text.contains("excuse explain"), "{text}");
    }

    #[test]
    fn a_single_kind() {
        assert_eq!(
            render_relocate(&response(vec![], vec![no_match(7), no_match(8)], 5)),
            "status: problems_found\n\
             excuse_file: test-excuses.txt\n\
             moved: 0\n\
             unresolved: 2\n\
             \x20 - kind: no_match\n\
             \x20   entry: lib/a.ex:20-22\n\
             \x20   line: 7\n\
             \x20   reason: r\n\
             \x20 - kind: no_match\n\
             \x20   entry: lib/a.ex:20-22\n\
             \x20   line: 8\n\
             \x20   reason: r\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain relocate no_match\n"
        );
    }

    #[test]
    fn each_kind_once_in_the_order_of_its_first_problem() {
        let text = render_relocate(&response(
            vec![],
            vec![
                repeated_match(5),
                several_matches(7, 2, 2),
                repeated_match(9),
                Unresolved::Overlap {
                    entry: entry(11, "lib/c.ex:1-2", "r"),
                    target: at("lib/c.ex:5-6"),
                    entries: others(&[(12, "lib/c.ex:6")]),
                },
                no_match(13),
            ],
            5,
        ));
        assert!(
            text.ends_with(
                "\n\
                 how to fix them:\n\
                 \x20 excuse explain relocate repeated_match\n\
                 \x20 excuse explain relocate several_matches\n\
                 \x20 excuse explain relocate overlap\n\
                 \x20 excuse explain relocate no_match\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn kinds_cut_by_the_limit_are_pointed_to() {
        let text = render_relocate(&response(vec![], vec![no_match(7), repeated_match(8)], 1));
        assert!(text.contains("  and 1 other problem\n"), "{text}");
        assert!(
            text.ends_with(
                "\n\
                 how to fix them:\n\
                 \x20 excuse explain relocate no_match\n\
                 \x20 excuse explain relocate repeated_match\n"
            ),
            "{text}"
        );
        let text = render_relocate(&response(vec![], vec![no_match(7)], 0));
        assert_eq!(
            text,
            "status: problems_found\n\
             excuse_file: test-excuses.txt\n\
             moved: 0\n\
             unresolved: 1\n\
             \n\
             how to fix it:\n\
             \x20 excuse explain relocate no_match\n"
        );
    }
}
